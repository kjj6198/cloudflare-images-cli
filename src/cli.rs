use std::path::PathBuf;

use anyhow::{bail, Result};
use clap::{Parser, Subcommand};
use serde_json::{Map, Value};

#[derive(Parser)]
#[command(
    name = "cfi",
    version,
    about = "Manage Cloudflare Images from the command line"
)]
pub struct Cli {
    /// Print raw JSON responses instead of human-readable output
    #[arg(long, global = true)]
    pub json: bool,

    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Store Cloudflare credentials in ~/.config/cfi/config.toml
    Login {
        /// Cloudflare account ID
        #[arg(long)]
        account_id: Option<String>,

        /// API token with Cloudflare Images read/write permission
        #[arg(long)]
        api_token: Option<String>,

        /// Account hash used to build imagedelivery.net URLs
        #[arg(long)]
        account_hash: Option<String>,

        /// Custom delivery domain used to build URLs as https://domain/id/variant
        #[arg(long)]
        delivery_domain: Option<String>,

        /// Skip validating the credentials against the Cloudflare API
        #[arg(long)]
        no_verify: bool,
    },

    /// Show the currently configured account (no network calls)
    Whoami,

    /// Upload an image from a local file or a remote URL
    Upload {
        /// Path to the image file
        #[arg(required_unless_present = "url")]
        file: Option<PathBuf>,

        /// Fetch the image from this URL instead of a local file
        #[arg(long, conflicts_with = "file")]
        url: Option<String>,

        /// Custom image ID (defaults to a server-generated UUID)
        #[arg(long)]
        id: Option<String>,

        /// Metadata as KEY=VALUE, repeatable
        #[arg(long = "metadata", value_name = "KEY=VALUE")]
        metadata: Vec<String>,

        /// Require signed URLs to access this image
        #[arg(long)]
        require_signed_urls: bool,
    },

    /// List images in the account
    List {
        #[arg(long, default_value_t = 1)]
        page: u32,

        /// Images per page (Cloudflare allows 10-10000)
        #[arg(long, default_value_t = 50)]
        per_page: u32,

        /// Filter by the creator field (pass an empty string for images
        /// without a creator)
        #[arg(long)]
        creator: Option<String>,
    },

    /// Show details for a single image
    Get { id: String },

    /// Download the original image bytes
    Download {
        id: String,

        /// Output file path (defaults to the image ID in the current directory)
        #[arg(short, long)]
        output: Option<PathBuf>,
    },

    /// Update an image's metadata or signed-URL requirement
    Update {
        id: String,

        /// Metadata as KEY=VALUE, repeatable (replaces existing metadata)
        #[arg(long = "metadata", value_name = "KEY=VALUE")]
        metadata: Vec<String>,

        /// Set whether signed URLs are required
        #[arg(long, value_name = "true|false")]
        require_signed_urls: Option<bool>,
    },

    /// Delete an image
    Delete { id: String },

    /// Print the delivery URL for an image
    Url {
        id: String,

        /// Variant name
        #[arg(long, default_value = "public")]
        variant: String,
    },

    /// Show Cloudflare Images usage statistics
    Stats,
}

pub fn parse_metadata(pairs: &[String]) -> Result<Option<Map<String, Value>>> {
    if pairs.is_empty() {
        return Ok(None);
    }

    let mut map = Map::new();
    for pair in pairs {
        let Some((key, value)) = pair.split_once('=') else {
            bail!("invalid metadata '{pair}', expected KEY=VALUE");
        };
        if key.is_empty() {
            bail!("invalid metadata '{pair}', key must not be empty");
        }
        map.insert(key.to_string(), Value::String(value.to_string()));
    }
    Ok(Some(map))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_metadata_returns_none_for_empty_input() {
        assert_eq!(parse_metadata(&[]).unwrap(), None);
    }

    #[test]
    fn parse_metadata_parses_key_value_pairs() {
        let pairs = vec!["author=kalan".to_string(), "env=prod".to_string()];
        let map = parse_metadata(&pairs).unwrap().unwrap();
        assert_eq!(map["author"], "kalan");
        assert_eq!(map["env"], "prod");
    }

    #[test]
    fn parse_metadata_keeps_equals_signs_in_value() {
        let pairs = vec!["query=a=b".to_string()];
        let map = parse_metadata(&pairs).unwrap().unwrap();
        assert_eq!(map["query"], "a=b");
    }

    #[test]
    fn parse_metadata_rejects_pairs_without_equals() {
        assert!(parse_metadata(&["nodelimiter".to_string()]).is_err());
    }

    #[test]
    fn parse_metadata_rejects_empty_keys() {
        assert!(parse_metadata(&["=value".to_string()]).is_err());
    }

    #[test]
    fn cli_definition_is_valid() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }
}
