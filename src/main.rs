mod api;
mod cli;
mod config;
mod output;
mod table;

use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;

use anyhow::{bail, Context, Result};
use clap::Parser;
use serde_json::json;

use api::{Client, UploadOptions};
use cli::{Cli, Command};

fn main() {
    if let Err(error) = run() {
        eprintln!("error: {error:#}");
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    let cli = Cli::parse();

    match cli.command {
        Command::Login {
            account_id,
            api_token,
            account_hash,
            delivery_domain,
            no_verify,
        } => login(
            account_id,
            api_token,
            account_hash,
            delivery_domain,
            no_verify,
        ),
        Command::Whoami => whoami(),
        Command::Upload {
            file,
            url,
            id,
            metadata,
            require_signed_urls,
        } => upload(file, url, id, metadata, require_signed_urls, cli.json),
        Command::List {
            page,
            per_page,
            creator,
        } => list(page, per_page, creator, cli.json),
        Command::Get { id } => get(&id, cli.json),
        Command::Download { id, output } => download(&id, output),
        Command::Update {
            id,
            metadata,
            require_signed_urls,
        } => update(&id, metadata, require_signed_urls, cli.json),
        Command::Delete { id } => delete(&id, cli.json),
        Command::Url { id, variant } => url(&id, &variant),
        Command::Stats => stats(cli.json),
    }
}

fn login(
    account_id: Option<String>,
    api_token: Option<String>,
    account_hash: Option<String>,
    delivery_domain: Option<String>,
    no_verify: bool,
) -> Result<()> {
    let account_id = match account_id {
        Some(value) => value,
        None => prompt_required("Cloudflare account ID")?,
    };
    let api_token = match api_token {
        Some(value) => value,
        None => prompt_token()?,
    };
    let account_hash = match account_hash {
        Some(value) => Some(value),
        None if io::stdin().is_terminal() => {
            prompt_optional("Account hash for delivery URLs (optional, press Enter to skip)")?
        }
        None => None,
    };
    let delivery_domain = match delivery_domain {
        Some(value) => Some(value),
        None if io::stdin().is_terminal() => prompt_optional(
            "Custom delivery domain, e.g. image.example.com (optional, press Enter to skip)",
        )?,
        None => None,
    };

    let credentials = config::Credentials {
        account_id: account_id.clone(),
        api_token: api_token.clone(),
        account_hash: account_hash.clone(),
        delivery_domain: delivery_domain.clone(),
    };

    if no_verify {
        println!("Skipping credential verification (--no-verify).");
    } else {
        Client::new(&credentials)?.verify().context(
            "credential verification failed, nothing was saved (use --no-verify to skip)",
        )?;
        println!("Credentials verified against the Cloudflare API.");
    }

    let stored = config::StoredConfig {
        account_id: Some(account_id),
        api_token: Some(api_token),
        account_hash,
        delivery_domain,
    };
    let path = config::save(&stored)?;
    println!("Saved credentials to {}", path.display());
    Ok(())
}

fn whoami() -> Result<()> {
    let credentials = config::load()?;
    println!("Account ID:   {}", credentials.account_id);
    println!(
        "API token:    {}",
        output::mask_secret(&credentials.api_token)
    );
    println!(
        "Account hash: {}",
        credentials.account_hash.as_deref().unwrap_or("(not set)")
    );
    println!(
        "Delivery domain: {}",
        credentials
            .delivery_domain
            .as_deref()
            .unwrap_or("(not set)")
    );
    println!("Config file:  {}", config::config_path()?.display());
    Ok(())
}

fn upload(
    file: Option<PathBuf>,
    url: Option<String>,
    id: Option<String>,
    metadata: Vec<String>,
    require_signed_urls: bool,
    json_mode: bool,
) -> Result<()> {
    let credentials = config::load()?;
    let client = Client::new(&credentials)?;
    let options = UploadOptions {
        id,
        metadata: cli::parse_metadata(&metadata)?,
        require_signed_urls,
    };

    let image = match (&file, &url) {
        (Some(path), None) => client.upload_file(path, &options)?,
        (None, Some(remote)) => client.upload_url(remote, &options)?,
        _ => bail!("provide either a file path or --url"),
    };

    if json_mode {
        return output::print_json(&image);
    }
    println!("Uploaded successfully.");
    output::print_image(&image, &credentials);
    Ok(())
}

fn list(page: u32, per_page: u32, creator: Option<String>, json_mode: bool) -> Result<()> {
    let credentials = config::load()?;
    let response = Client::new(&credentials)?.list(page, per_page, creator.as_deref())?;

    if json_mode {
        return output::print_json(&json!({
            "images": response.images,
            "result_info": response.result_info,
        }));
    }
    output::print_image_list(&response.images, &response.result_info);
    Ok(())
}

fn get(id: &str, json_mode: bool) -> Result<()> {
    let credentials = config::load()?;
    let image = Client::new(&credentials)?.get(id)?;

    if json_mode {
        return output::print_json(&image);
    }
    output::print_image(&image, &credentials);
    Ok(())
}

fn download(id: &str, output_path: Option<PathBuf>) -> Result<()> {
    let credentials = config::load()?;
    let bytes = Client::new(&credentials)?.download(id)?;

    let path = output_path.unwrap_or_else(|| PathBuf::from(id));
    std::fs::write(&path, &bytes).with_context(|| format!("failed to write {}", path.display()))?;
    println!("Saved {} bytes to {}", bytes.len(), path.display());
    Ok(())
}

fn update(
    id: &str,
    metadata: Vec<String>,
    require_signed_urls: Option<bool>,
    json_mode: bool,
) -> Result<()> {
    let credentials = config::load()?;
    let image = Client::new(&credentials)?.update(
        id,
        cli::parse_metadata(&metadata)?,
        require_signed_urls,
    )?;

    if json_mode {
        return output::print_json(&image);
    }
    println!("Updated successfully.");
    output::print_image(&image, &credentials);
    Ok(())
}

fn delete(id: &str, json_mode: bool) -> Result<()> {
    let credentials = config::load()?;
    Client::new(&credentials)?.delete(id)?;

    if json_mode {
        return output::print_json(&json!({ "deleted": id }));
    }
    println!("Deleted {id}");
    Ok(())
}

fn url(id: &str, variant: &str) -> Result<()> {
    let credentials = config::load()?;
    let Some(url) = output::delivery_url(&credentials, id, variant) else {
        bail!(
            "no delivery domain or account hash configured. Run `cfi login --delivery-domain <DOMAIN>` or set {} / {}",
            config::ENV_DELIVERY_DOMAIN,
            config::ENV_ACCOUNT_HASH
        );
    };
    println!("{url}");
    Ok(())
}

fn stats(json_mode: bool) -> Result<()> {
    let credentials = config::load()?;
    let stats = Client::new(&credentials)?.stats()?;

    if json_mode {
        return output::print_json(&stats);
    }
    output::print_stats(&stats);
    Ok(())
}

fn prompt_required(label: &str) -> Result<String> {
    let value = prompt(label)?;
    if value.is_empty() {
        bail!("{label} must not be empty");
    }
    Ok(value)
}

fn prompt_optional(label: &str) -> Result<Option<String>> {
    let value = prompt(label)?;
    if value.is_empty() {
        return Ok(None);
    }
    Ok(Some(value))
}

fn prompt(label: &str) -> Result<String> {
    if !io::stdin().is_terminal() {
        bail!("stdin is not a terminal; pass --account-id/--api-token/--account-hash/--delivery-domain instead");
    }
    print!("{label}: ");
    io::stdout().flush()?;
    let mut buffer = String::new();
    io::stdin()
        .read_line(&mut buffer)
        .context("failed to read input")?;
    Ok(buffer.trim().to_string())
}

fn prompt_token() -> Result<String> {
    if !io::stdin().is_terminal() {
        bail!("stdin is not a terminal; pass --api-token instead");
    }
    let token = rpassword::prompt_password("API token (input hidden): ")
        .context("failed to read API token")?;
    let token = token.trim().to_string();
    if token.is_empty() {
        bail!("API token must not be empty");
    }
    Ok(token)
}
