use std::fs;
use std::path::Path;

use assert_cmd::Command;
use httpmock::prelude::*;
use predicates::prelude::*;
use serde_json::json;
use tempfile::TempDir;

const ACCOUNT_ID: &str = "acc-123";
const API_TOKEN: &str = "test-token-abcdef";
const ACCOUNT_HASH: &str = "hash-xyz";
const DELIVERY_DOMAIN: &str = "image.kalan.dev";

// On Windows, a child process spawned without SYSTEMROOT cannot initialize
// Winsock and every TCP connection fails with os error 10106.
fn bare_cfi() -> Command {
    let mut command = Command::cargo_bin("cfi").expect("binary builds");
    command.env_clear();
    if cfg!(windows) {
        if let Ok(system_root) = std::env::var("SYSTEMROOT") {
            command.env("SYSTEMROOT", system_root);
        }
    }
    command
}

fn cfi(server: &MockServer, config_dir: &Path) -> Command {
    let mut command = bare_cfi();
    command
        .env("CFI_API_BASE", server.base_url())
        .env("CFI_CONFIG_DIR", config_dir)
        .env("CF_ACCOUNT_ID", ACCOUNT_ID)
        .env("CF_IMAGES_API_TOKEN", API_TOKEN)
        .env("CF_IMAGES_ACCOUNT_HASH", ACCOUNT_HASH);
    command
}

fn images_path(suffix: &str) -> String {
    format!("/accounts/{ACCOUNT_ID}/images/v1{suffix}")
}

fn sample_image() -> serde_json::Value {
    json!({
        "id": "img-1",
        "filename": "photo.jpg",
        "uploaded": "2026-07-02T10:00:00Z",
        "requireSignedURLs": false,
        "variants": [format!("https://imagedelivery.net/{ACCOUNT_HASH}/img-1/public")],
    })
}

fn success_body(result: serde_json::Value) -> serde_json::Value {
    json!({ "success": true, "errors": [], "messages": [], "result": result })
}

#[test]
fn login_saves_config_after_verifying_credentials() {
    let server = MockServer::start();
    let config_dir = TempDir::new().unwrap();

    let verify = server.mock(|when, then| {
        when.method(GET)
            .path(images_path(""))
            .header("authorization", format!("Bearer {API_TOKEN}"));
        then.status(200)
            .json_body(success_body(json!({ "images": [] })));
    });

    cfi(&server, config_dir.path())
        .args([
            "login",
            "--account-id",
            ACCOUNT_ID,
            "--api-token",
            API_TOKEN,
            "--account-hash",
            ACCOUNT_HASH,
            "--delivery-domain",
            DELIVERY_DOMAIN,
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Credentials verified"))
        .stdout(predicate::str::contains("Saved credentials to"));

    verify.assert();

    let saved = fs::read_to_string(config_dir.path().join("config.toml")).unwrap();
    assert!(saved.contains(ACCOUNT_ID));
    assert!(saved.contains(API_TOKEN));
    assert!(saved.contains(ACCOUNT_HASH));
    assert!(saved.contains(DELIVERY_DOMAIN));
}

#[test]
fn login_with_no_verify_skips_the_api_call() {
    let server = MockServer::start();
    let config_dir = TempDir::new().unwrap();

    cfi(&server, config_dir.path())
        .args([
            "login",
            "--no-verify",
            "--account-id",
            ACCOUNT_ID,
            "--api-token",
            API_TOKEN,
            "--account-hash",
            ACCOUNT_HASH,
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Skipping credential verification"));

    assert!(config_dir.path().join("config.toml").exists());
}

#[test]
fn login_with_rejected_credentials_saves_nothing() {
    let server = MockServer::start();
    let config_dir = TempDir::new().unwrap();

    server.mock(|when, then| {
        when.method(GET).path(images_path(""));
        then.status(403).json_body(json!({
            "success": false,
            "errors": [{ "code": 10000, "message": "Authentication error" }],
            "result": null,
        }));
    });

    cfi(&server, config_dir.path())
        .args([
            "login",
            "--account-id",
            ACCOUNT_ID,
            "--api-token",
            "bad-token",
            "--account-hash",
            ACCOUNT_HASH,
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("Authentication error"));

    assert!(!config_dir.path().join("config.toml").exists());
}

#[cfg(unix)]
#[test]
fn login_writes_config_with_owner_only_permissions() {
    use std::os::unix::fs::PermissionsExt;

    let server = MockServer::start();
    let config_dir = TempDir::new().unwrap();

    cfi(&server, config_dir.path())
        .args([
            "login",
            "--no-verify",
            "--account-id",
            ACCOUNT_ID,
            "--api-token",
            API_TOKEN,
            "--account-hash",
            ACCOUNT_HASH,
        ])
        .assert()
        .success();

    let mode = fs::metadata(config_dir.path().join("config.toml"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o600);
}

#[test]
fn whoami_masks_the_api_token() {
    let server = MockServer::start();
    let config_dir = TempDir::new().unwrap();

    cfi(&server, config_dir.path())
        .arg("whoami")
        .assert()
        .success()
        .stdout(predicate::str::contains(ACCOUNT_ID))
        .stdout(predicate::str::contains(ACCOUNT_HASH))
        .stdout(predicate::str::contains(API_TOKEN).not());
}

#[test]
fn upload_posts_multipart_file_with_metadata() {
    let server = MockServer::start();
    let config_dir = TempDir::new().unwrap();

    let image_dir = TempDir::new().unwrap();
    let image_path = image_dir.path().join("photo.jpg");
    fs::write(&image_path, b"fake-jpeg-bytes").unwrap();

    let upload = server.mock(|when, then| {
        when.method(POST)
            .path(images_path(""))
            .header("authorization", format!("Bearer {API_TOKEN}"))
            .header_exists("content-type")
            .body_contains("name=\"file\"")
            .body_contains("fake-jpeg-bytes")
            .body_contains("name=\"id\"")
            .body_contains("custom-id")
            .body_contains("name=\"metadata\"")
            .body_contains("\"author\":\"kalan\"")
            .body_contains("name=\"requireSignedURLs\"");
        then.status(200).json_body(success_body(sample_image()));
    });

    cfi(&server, config_dir.path())
        .args([
            "upload",
            image_path.to_str().unwrap(),
            "--id",
            "custom-id",
            "--metadata",
            "author=kalan",
            "--require-signed-urls",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Uploaded successfully."))
        .stdout(predicate::str::contains("img-1"))
        .stdout(predicate::str::contains("imagedelivery.net"));

    upload.assert();
}

#[test]
fn upload_from_url_sends_url_form_field() {
    let server = MockServer::start();
    let config_dir = TempDir::new().unwrap();

    let upload = server.mock(|when, then| {
        when.method(POST)
            .path(images_path(""))
            .body_contains("name=\"url\"")
            .body_contains("https://example.com/photo.jpg");
        then.status(200).json_body(success_body(sample_image()));
    });

    cfi(&server, config_dir.path())
        .args(["upload", "--url", "https://example.com/photo.jpg"])
        .assert()
        .success()
        .stdout(predicate::str::contains("img-1"));

    upload.assert();
}

#[test]
fn upload_missing_file_fails_without_calling_the_api() {
    let server = MockServer::start();
    let config_dir = TempDir::new().unwrap();

    cfi(&server, config_dir.path())
        .args(["upload", "/nonexistent/photo.jpg"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("file not found"));
}

#[test]
fn list_prints_images_and_pagination() {
    let server = MockServer::start();
    let config_dir = TempDir::new().unwrap();

    let list = server.mock(|when, then| {
        when.method(GET)
            .path(images_path(""))
            .query_param("page", "2")
            .query_param("per_page", "10");
        then.status(200).json_body(json!({
            "success": true,
            "errors": [],
            "result": { "images": [sample_image()] },
            "result_info": { "page": 2, "per_page": 10, "count": 1, "total_count": 11 },
        }));
    });

    cfi(&server, config_dir.path())
        .args(["list", "--page", "2", "--per-page", "10"])
        .assert()
        .success()
        .stdout(predicate::str::contains("│ ID"))
        .stdout(predicate::str::contains("│ img-1"))
        .stdout(predicate::str::contains("photo.jpg"))
        .stdout(predicate::str::starts_with("┌"))
        .stdout(predicate::str::contains("Showing 1 of 11 images."));

    list.assert();
}

#[test]
fn list_forwards_the_creator_filter() {
    let server = MockServer::start();
    let config_dir = TempDir::new().unwrap();

    let list = server.mock(|when, then| {
        when.method(GET)
            .path(images_path(""))
            .query_param("creator", "user-42");
        then.status(200)
            .json_body(success_body(json!({ "images": [] })));
    });

    cfi(&server, config_dir.path())
        .args(["list", "--creator", "user-42"])
        .assert()
        .success();

    list.assert();
}

#[test]
fn get_prints_image_details() {
    let server = MockServer::start();
    let config_dir = TempDir::new().unwrap();

    server.mock(|when, then| {
        when.method(GET).path(images_path("/img-1"));
        then.status(200).json_body(success_body(sample_image()));
    });

    cfi(&server, config_dir.path())
        .args(["get", "img-1"])
        .assert()
        .success()
        .stdout(predicate::str::contains("img-1"))
        .stdout(predicate::str::contains("photo.jpg"));
}

#[test]
fn get_with_json_flag_prints_raw_result() {
    let server = MockServer::start();
    let config_dir = TempDir::new().unwrap();

    server.mock(|when, then| {
        when.method(GET).path(images_path("/img-1"));
        then.status(200).json_body(success_body(sample_image()));
    });

    let assert = cfi(&server, config_dir.path())
        .args(["get", "img-1", "--json"])
        .assert()
        .success();

    let stdout = String::from_utf8(assert.get_output().stdout.clone()).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    assert_eq!(parsed["id"], "img-1");
    assert_eq!(parsed["filename"], "photo.jpg");
}

#[test]
fn download_writes_image_bytes_to_file() {
    let server = MockServer::start();
    let config_dir = TempDir::new().unwrap();
    let out_dir = TempDir::new().unwrap();
    let out_path = out_dir.path().join("saved.jpg");

    server.mock(|when, then| {
        when.method(GET).path(images_path("/img-1/blob"));
        then.status(200)
            .header("content-type", "image/jpeg")
            .body("raw-image-bytes");
    });

    cfi(&server, config_dir.path())
        .args(["download", "img-1", "--output", out_path.to_str().unwrap()])
        .assert()
        .success()
        .stdout(predicate::str::contains("Saved 15 bytes"));

    assert_eq!(fs::read(&out_path).unwrap(), b"raw-image-bytes");
}

#[test]
fn update_sends_patch_with_metadata_and_signed_urls() {
    let server = MockServer::start();
    let config_dir = TempDir::new().unwrap();

    let update = server.mock(|when, then| {
        when.method("PATCH")
            .path(images_path("/img-1"))
            .json_body(json!({
                "metadata": { "author": "kalan" },
                "requireSignedURLs": true,
            }));
        then.status(200).json_body(success_body(sample_image()));
    });

    cfi(&server, config_dir.path())
        .args([
            "update",
            "img-1",
            "--metadata",
            "author=kalan",
            "--require-signed-urls",
            "true",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("Updated successfully."));

    update.assert();
}

#[test]
fn update_without_changes_fails() {
    let server = MockServer::start();
    let config_dir = TempDir::new().unwrap();

    cfi(&server, config_dir.path())
        .args(["update", "img-1"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("nothing to update"));
}

#[test]
fn delete_calls_the_delete_endpoint() {
    let server = MockServer::start();
    let config_dir = TempDir::new().unwrap();

    let delete = server.mock(|when, then| {
        when.method(DELETE).path(images_path("/img-1"));
        then.status(200).json_body(success_body(json!({})));
    });

    cfi(&server, config_dir.path())
        .args(["delete", "img-1"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Deleted img-1"));

    delete.assert();
}

#[test]
fn url_builds_delivery_url_from_account_hash() {
    let server = MockServer::start();
    let config_dir = TempDir::new().unwrap();

    cfi(&server, config_dir.path())
        .args(["url", "img-1", "--variant", "thumbnail"])
        .assert()
        .success()
        .stdout(predicate::str::contains(format!(
            "https://imagedelivery.net/{ACCOUNT_HASH}/img-1/thumbnail"
        )));
}

#[test]
fn url_prefers_custom_delivery_domain() {
    let server = MockServer::start();
    let config_dir = TempDir::new().unwrap();

    cfi(&server, config_dir.path())
        .env("CF_IMAGES_DELIVERY_DOMAIN", DELIVERY_DOMAIN)
        .args(["url", "img-1", "--variant", "normal"])
        .assert()
        .success()
        .stdout(predicate::str::contains(format!(
            "https://{DELIVERY_DOMAIN}/img-1/normal"
        )));
}

#[test]
fn url_without_account_hash_fails_with_hint() {
    let server = MockServer::start();
    let config_dir = TempDir::new().unwrap();

    let mut command = bare_cfi();
    command
        .env("CFI_API_BASE", server.base_url())
        .env("CFI_CONFIG_DIR", config_dir.path())
        .env("CF_ACCOUNT_ID", ACCOUNT_ID)
        .env("CF_IMAGES_API_TOKEN", API_TOKEN);

    command
        .args(["url", "img-1"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("CF_IMAGES_DELIVERY_DOMAIN"))
        .stderr(predicate::str::contains("CF_IMAGES_ACCOUNT_HASH"));
}

#[test]
fn stats_prints_usage() {
    let server = MockServer::start();
    let config_dir = TempDir::new().unwrap();

    server.mock(|when, then| {
        when.method(GET).path(images_path("/stats"));
        then.status(200).json_body(success_body(json!({
            "count": { "current": 42, "allowed": 100000 },
        })));
    });

    cfi(&server, config_dir.path())
        .arg("stats")
        .assert()
        .success()
        .stdout(predicate::str::contains("Images used: 42 / 100000"));
}

#[test]
fn api_errors_are_reported_with_message_and_code() {
    let server = MockServer::start();
    let config_dir = TempDir::new().unwrap();

    server.mock(|when, then| {
        when.method(GET).path(images_path("/missing"));
        then.status(404).json_body(json!({
            "success": false,
            "errors": [{ "code": 5404, "message": "Image not found" }],
            "result": null,
        }));
    });

    cfi(&server, config_dir.path())
        .args(["get", "missing"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("Image not found"))
        .stderr(predicate::str::contains("5404"));
}

#[test]
fn commands_fail_with_hint_when_no_credentials_exist() {
    let server = MockServer::start();
    let config_dir = TempDir::new().unwrap();

    let mut command = bare_cfi();
    command
        .env("CFI_API_BASE", server.base_url())
        .env("CFI_CONFIG_DIR", config_dir.path());

    command
        .arg("list")
        .assert()
        .failure()
        .stderr(predicate::str::contains("cfi login"));
}

#[test]
fn credentials_are_read_from_config_file_when_env_is_absent() {
    let server = MockServer::start();
    let config_dir = TempDir::new().unwrap();
    fs::write(
        config_dir.path().join("config.toml"),
        format!(
            "account_id = \"{ACCOUNT_ID}\"\napi_token = \"{API_TOKEN}\"\naccount_hash = \"{ACCOUNT_HASH}\"\n"
        ),
    )
    .unwrap();

    server.mock(|when, then| {
        when.method(GET)
            .path(images_path(""))
            .header("authorization", format!("Bearer {API_TOKEN}"));
        then.status(200).json_body(json!({
            "success": true,
            "errors": [],
            "result": { "images": [] },
            "result_info": { "count": 0, "total_count": 0 },
        }));
    });

    let mut command = bare_cfi();
    command
        .env("CFI_API_BASE", server.base_url())
        .env("CFI_CONFIG_DIR", config_dir.path());

    command
        .arg("list")
        .assert()
        .success()
        .stdout(predicate::str::contains("No images found."));
}
