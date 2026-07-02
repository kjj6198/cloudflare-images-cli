use anyhow::Result;
use serde_json::Value;

use crate::table::Table;

pub fn delivery_url(account_hash: &str, image_id: &str, variant: &str) -> String {
    format!("https://imagedelivery.net/{account_hash}/{image_id}/{variant}")
}

pub fn print_json(value: &Value) -> Result<()> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

pub fn print_image(image: &Value, account_hash: Option<&str>) {
    print_field("ID", image.get("id"));
    print_field("Filename", image.get("filename"));
    print_field("Uploaded", image.get("uploaded"));
    print_field("Signed URLs", image.get("requireSignedURLs"));

    if let Some(meta) = image.get("meta").filter(|m| !m.is_null()) {
        println!("{:<12} {}", "Metadata:", compact(meta));
    }

    match image.get("variants").and_then(Value::as_array) {
        Some(variants) if !variants.is_empty() => {
            println!("Variants:");
            for variant in variants {
                println!("  {}", as_text(variant));
            }
        }
        _ => {
            if let (Some(hash), Some(id)) = (account_hash, image.get("id").and_then(Value::as_str))
            {
                println!("{:<12} {}", "URL:", delivery_url(hash, id, "public"));
            }
        }
    }
}

pub fn print_image_list(images: &Value, result_info: &Value) {
    let Some(images) = images.as_array().filter(|list| !list.is_empty()) else {
        println!("No images found.");
        return;
    };

    let mut table = Table::new(["ID", "UPLOADED", "FILENAME", "SIGNED"]);
    for image in images {
        table.add_row([
            as_text(image.get("id").unwrap_or(&Value::Null)),
            as_text(image.get("uploaded").unwrap_or(&Value::Null)),
            as_text(image.get("filename").unwrap_or(&Value::Null)),
            as_text(image.get("requireSignedURLs").unwrap_or(&Value::Null)),
        ]);
    }
    println!("{}", table.render());

    if let (Some(count), Some(total)) = (
        result_info.get("count").and_then(Value::as_u64),
        result_info.get("total_count").and_then(Value::as_u64),
    ) {
        println!("\nShowing {count} of {total} images.");
    }
}

pub fn print_stats(stats: &Value) {
    let current = stats.pointer("/count/current");
    let allowed = stats.pointer("/count/allowed");
    match (current, allowed) {
        (Some(current), Some(allowed)) => {
            println!("Images used: {} / {}", as_text(current), as_text(allowed));
        }
        _ => println!("{}", compact(stats)),
    }
}

fn print_field(label: &str, value: Option<&Value>) {
    if let Some(value) = value.filter(|v| !v.is_null()) {
        println!("{:<12} {}", format!("{label}:"), as_text(value));
    }
}

fn as_text(value: &Value) -> String {
    match value {
        Value::String(s) => s.clone(),
        Value::Null => "-".to_string(),
        other => other.to_string(),
    }
}

fn compact(value: &Value) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| value.to_string())
}

pub fn mask_secret(secret: &str) -> String {
    let chars: Vec<char> = secret.chars().collect();
    if chars.len() <= 8 {
        return "********".to_string();
    }
    let head: String = chars[..4].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}…{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delivery_url_builds_imagedelivery_link() {
        assert_eq!(
            delivery_url("hash123", "img456", "public"),
            "https://imagedelivery.net/hash123/img456/public"
        );
    }

    #[test]
    fn mask_secret_hides_middle_of_long_tokens() {
        assert_eq!(mask_secret("abcd1234efgh5678"), "abcd…5678");
    }

    #[test]
    fn mask_secret_fully_hides_short_tokens() {
        assert_eq!(mask_secret("short"), "********");
    }
}
