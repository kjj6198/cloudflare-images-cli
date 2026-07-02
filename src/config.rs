use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

pub const ENV_ACCOUNT_ID: &str = "CF_ACCOUNT_ID";
pub const ENV_API_TOKEN: &str = "CF_IMAGES_API_TOKEN";
pub const ENV_ACCOUNT_HASH: &str = "CF_IMAGES_ACCOUNT_HASH";
pub const ENV_DELIVERY_DOMAIN: &str = "CF_IMAGES_DELIVERY_DOMAIN";
pub const ENV_CONFIG_DIR: &str = "CFI_CONFIG_DIR";

const CONFIG_FILE: &str = "config.toml";

/// What is persisted on disk. Every field is optional so a partial file
/// (e.g. only `account_hash`) can be combined with environment variables.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StoredConfig {
    pub account_id: Option<String>,
    pub api_token: Option<String>,
    pub account_hash: Option<String>,
    /// Custom domain that serves images as https://<domain>/<id>/<variant>,
    /// e.g. "image.example.com".
    pub delivery_domain: Option<String>,
}

/// Fully resolved credentials required to talk to the API.
#[derive(Debug, Clone)]
pub struct Credentials {
    pub account_id: String,
    pub api_token: String,
    pub account_hash: Option<String>,
    pub delivery_domain: Option<String>,
}

pub fn config_dir() -> Result<PathBuf> {
    if let Ok(dir) = env::var(ENV_CONFIG_DIR) {
        return Ok(PathBuf::from(dir));
    }
    if let Ok(xdg) = env::var("XDG_CONFIG_HOME") {
        return Ok(PathBuf::from(xdg).join("cfi"));
    }
    let home = env::home_dir().context("could not determine home directory")?;
    Ok(home.join(".config").join("cfi"))
}

pub fn config_path() -> Result<PathBuf> {
    Ok(config_dir()?.join(CONFIG_FILE))
}

pub fn load_stored_from(path: &Path) -> Result<StoredConfig> {
    if !path.exists() {
        return Ok(StoredConfig::default());
    }
    let raw = fs::read_to_string(path)
        .with_context(|| format!("failed to read config file {}", path.display()))?;
    toml::from_str(&raw).with_context(|| format!("invalid config file {}", path.display()))
}

pub fn save_to(dir: &Path, config: &StoredConfig) -> Result<PathBuf> {
    fs::create_dir_all(dir)
        .with_context(|| format!("failed to create config directory {}", dir.display()))?;

    let path = dir.join(CONFIG_FILE);
    let contents = toml::to_string_pretty(config).context("failed to serialize config")?;
    fs::write(&path, contents)
        .with_context(|| format!("failed to write config file {}", path.display()))?;

    restrict_permissions(dir, &path)?;
    Ok(path)
}

#[cfg(unix)]
fn restrict_permissions(dir: &Path, file: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;

    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
        .with_context(|| format!("failed to set permissions on {}", dir.display()))?;
    fs::set_permissions(file, fs::Permissions::from_mode(0o600))
        .with_context(|| format!("failed to set permissions on {}", file.display()))?;
    Ok(())
}

#[cfg(not(unix))]
fn restrict_permissions(_dir: &Path, _file: &Path) -> Result<()> {
    Ok(())
}

pub fn save(config: &StoredConfig) -> Result<PathBuf> {
    save_to(&config_dir()?, config)
}

/// Combine the stored config with explicit overrides (environment variables
/// take precedence over the file).
pub fn resolve(
    stored: StoredConfig,
    account_id: Option<String>,
    api_token: Option<String>,
    account_hash: Option<String>,
    delivery_domain: Option<String>,
) -> Result<Credentials> {
    let Some(account_id) = account_id.or(stored.account_id) else {
        bail!(missing_credential_message("account ID", ENV_ACCOUNT_ID));
    };
    let Some(api_token) = api_token.or(stored.api_token) else {
        bail!(missing_credential_message("API token", ENV_API_TOKEN));
    };
    Ok(Credentials {
        account_id,
        api_token,
        account_hash: account_hash.or(stored.account_hash),
        delivery_domain: delivery_domain.or(stored.delivery_domain),
    })
}

fn missing_credential_message(what: &str, env_var: &str) -> String {
    format!("no {what} configured. Run `cfi login` or set the {env_var} environment variable")
}

pub fn load() -> Result<Credentials> {
    let stored = load_stored_from(&config_path()?)?;
    resolve(
        stored,
        env::var(ENV_ACCOUNT_ID).ok(),
        env::var(ENV_API_TOKEN).ok(),
        env::var(ENV_ACCOUNT_HASH).ok(),
        env::var(ENV_DELIVERY_DOMAIN).ok(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    fn sample() -> StoredConfig {
        StoredConfig {
            account_id: Some("acc-123".to_string()),
            api_token: Some("token-abc".to_string()),
            account_hash: Some("hash-xyz".to_string()),
            delivery_domain: Some("images.example.com".to_string()),
        }
    }

    #[test]
    fn save_and_load_roundtrip() {
        let dir = tempdir().unwrap();
        let path = save_to(dir.path(), &sample()).unwrap();

        let loaded = load_stored_from(&path).unwrap();
        assert_eq!(loaded, sample());
    }

    #[test]
    fn load_missing_file_returns_default() {
        let dir = tempdir().unwrap();
        let loaded = load_stored_from(&dir.path().join("config.toml")).unwrap();
        assert_eq!(loaded, StoredConfig::default());
    }

    #[test]
    fn load_invalid_file_fails() {
        let dir = tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, "not = [valid").unwrap();
        assert!(load_stored_from(&path).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn saved_file_is_owner_read_write_only() {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempdir().unwrap();
        let path = save_to(dir.path(), &sample()).unwrap();

        let file_mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        let dir_mode = fs::metadata(dir.path()).unwrap().permissions().mode() & 0o777;
        assert_eq!(file_mode, 0o600);
        assert_eq!(dir_mode, 0o700);
    }

    #[test]
    fn resolve_prefers_overrides_over_stored_values() {
        let creds = resolve(
            sample(),
            Some("env-acc".to_string()),
            None,
            Some("env-hash".to_string()),
            Some("env.example.com".to_string()),
        )
        .unwrap();

        assert_eq!(creds.account_id, "env-acc");
        assert_eq!(creds.api_token, "token-abc");
        assert_eq!(creds.account_hash.as_deref(), Some("env-hash"));
        assert_eq!(creds.delivery_domain.as_deref(), Some("env.example.com"));
    }

    #[test]
    fn resolve_fails_without_account_id() {
        let stored = StoredConfig {
            account_id: None,
            ..sample()
        };
        let err = resolve(stored, None, None, None, None).unwrap_err();
        assert!(err.to_string().contains(ENV_ACCOUNT_ID));
    }

    #[test]
    fn resolve_fails_without_api_token() {
        let stored = StoredConfig {
            api_token: None,
            ..sample()
        };
        let err = resolve(stored, None, None, None, None).unwrap_err();
        assert!(err.to_string().contains(ENV_API_TOKEN));
    }

    #[test]
    fn resolve_allows_missing_account_hash() {
        let stored = StoredConfig {
            account_hash: None,
            ..sample()
        };
        let creds = resolve(stored, None, None, None, None).unwrap();
        assert_eq!(creds.account_hash, None);
    }

    #[test]
    fn resolve_keeps_stored_delivery_domain_without_override() {
        let creds = resolve(sample(), None, None, None, None).unwrap();
        assert_eq!(creds.delivery_domain.as_deref(), Some("images.example.com"));
    }
}
