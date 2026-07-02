use std::env;
use std::path::Path;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use reqwest::blocking::multipart;
use serde::Deserialize;
use serde_json::{json, Map, Value};

use crate::config::Credentials;

pub const ENV_API_BASE: &str = "CFI_API_BASE";
const DEFAULT_API_BASE: &str = "https://api.cloudflare.com/client/v4";

#[derive(Debug, Deserialize)]
struct ApiError {
    code: Option<i64>,
    message: String,
}

#[derive(Debug, Deserialize)]
struct Envelope {
    success: bool,
    #[serde(default)]
    errors: Vec<ApiError>,
    #[serde(default)]
    result: Value,
    #[serde(default)]
    result_info: Value,
}

pub struct ListResponse {
    pub images: Value,
    pub result_info: Value,
}

pub struct Client {
    http: reqwest::blocking::Client,
    base: String,
    account_id: String,
    api_token: String,
}

impl Client {
    pub fn new(credentials: &Credentials) -> Result<Self> {
        let base = env::var(ENV_API_BASE).unwrap_or_else(|_| DEFAULT_API_BASE.to_string());
        let http = reqwest::blocking::Client::builder()
            .timeout(Duration::from_secs(120))
            .build()
            .context("failed to build HTTP client")?;

        Ok(Self {
            http,
            base: base.trim_end_matches('/').to_string(),
            account_id: credentials.account_id.clone(),
            api_token: credentials.api_token.clone(),
        })
    }

    fn images_url(&self, suffix: &str) -> String {
        format!(
            "{}/accounts/{}/images/v1{}",
            self.base, self.account_id, suffix
        )
    }

    fn authorized(
        &self,
        request: reqwest::blocking::RequestBuilder,
    ) -> reqwest::blocking::RequestBuilder {
        request.bearer_auth(&self.api_token)
    }

    fn parse(&self, response: reqwest::blocking::Response) -> Result<Envelope> {
        let status = response.status();
        let body = response.text().context("failed to read API response")?;

        let envelope: Envelope = serde_json::from_str(&body).map_err(|_| {
            anyhow!(
                "unexpected API response (HTTP {status}): {}",
                truncate(&body, 300)
            )
        })?;

        if !envelope.success {
            let details = if envelope.errors.is_empty() {
                format!("HTTP {status}")
            } else {
                envelope
                    .errors
                    .iter()
                    .map(|e| match e.code {
                        Some(code) => format!("{} (code {code})", e.message),
                        None => e.message.clone(),
                    })
                    .collect::<Vec<_>>()
                    .join("; ")
            };
            bail!("Cloudflare API error: {details}");
        }
        Ok(envelope)
    }

    /// Validate credentials by listing images, which exercises both the
    /// account ID and the token's Cloudflare Images permission.
    pub fn verify(&self) -> Result<()> {
        let response = self
            .authorized(self.http.get(self.images_url("")))
            .send()
            .context("failed to reach the Cloudflare API")?;
        self.parse(response)?;
        Ok(())
    }

    pub fn upload_file(&self, path: &Path, options: &UploadOptions) -> Result<Value> {
        if !path.is_file() {
            bail!("file not found: {}", path.display());
        }
        let form = options
            .apply(multipart::Form::new())?
            .file("file", path)
            .with_context(|| format!("failed to read {}", path.display()))?;
        self.upload(form)
    }

    pub fn upload_url(&self, url: &str, options: &UploadOptions) -> Result<Value> {
        let form = options
            .apply(multipart::Form::new())?
            .text("url", url.to_string());
        self.upload(form)
    }

    fn upload(&self, form: multipart::Form) -> Result<Value> {
        let response = self
            .authorized(self.http.post(self.images_url("")))
            .multipart(form)
            .send()
            .context("failed to upload image")?;
        Ok(self.parse(response)?.result)
    }

    pub fn list(&self, page: u32, per_page: u32, creator: Option<&str>) -> Result<ListResponse> {
        let mut request = self
            .authorized(self.http.get(self.images_url("")))
            .query(&[("page", page), ("per_page", per_page)]);
        if let Some(creator) = creator {
            request = request.query(&[("creator", creator)]);
        }
        let response = request.send().context("failed to list images")?;
        let envelope = self.parse(response)?;
        Ok(ListResponse {
            images: envelope
                .result
                .get("images")
                .cloned()
                .unwrap_or(Value::Null),
            result_info: envelope.result_info,
        })
    }

    pub fn get(&self, id: &str) -> Result<Value> {
        let response = self
            .authorized(self.http.get(self.images_url(&format!("/{id}"))))
            .send()
            .context("failed to fetch image")?;
        Ok(self.parse(response)?.result)
    }

    pub fn download(&self, id: &str) -> Result<Vec<u8>> {
        let response = self
            .authorized(self.http.get(self.images_url(&format!("/{id}/blob"))))
            .send()
            .context("failed to download image")?;

        let status = response.status();
        if !status.is_success() {
            let body = response.text().unwrap_or_default();
            if let Ok(envelope) = serde_json::from_str::<Envelope>(&body) {
                if let Some(error) = envelope.errors.first() {
                    bail!("Cloudflare API error: {}", error.message);
                }
            }
            bail!("failed to download image (HTTP {status})");
        }
        Ok(response
            .bytes()
            .context("failed to read image bytes")?
            .to_vec())
    }

    pub fn update(
        &self,
        id: &str,
        metadata: Option<Map<String, Value>>,
        require_signed_urls: Option<bool>,
    ) -> Result<Value> {
        let mut body = Map::new();
        if let Some(metadata) = metadata {
            body.insert("metadata".to_string(), Value::Object(metadata));
        }
        if let Some(required) = require_signed_urls {
            body.insert("requireSignedURLs".to_string(), Value::Bool(required));
        }
        if body.is_empty() {
            bail!("nothing to update: pass --metadata and/or --require-signed-urls");
        }

        let response = self
            .authorized(self.http.patch(self.images_url(&format!("/{id}"))))
            .json(&Value::Object(body))
            .send()
            .context("failed to update image")?;
        Ok(self.parse(response)?.result)
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        let response = self
            .authorized(self.http.delete(self.images_url(&format!("/{id}"))))
            .send()
            .context("failed to delete image")?;
        self.parse(response)?;
        Ok(())
    }

    pub fn stats(&self) -> Result<Value> {
        let response = self
            .authorized(self.http.get(self.images_url("/stats")))
            .send()
            .context("failed to fetch stats")?;
        Ok(self.parse(response)?.result)
    }
}

#[derive(Default)]
pub struct UploadOptions {
    pub id: Option<String>,
    pub metadata: Option<Map<String, Value>>,
    pub require_signed_urls: bool,
}

impl UploadOptions {
    fn apply(&self, mut form: multipart::Form) -> Result<multipart::Form> {
        if let Some(id) = &self.id {
            form = form.text("id", id.clone());
        }
        if let Some(metadata) = &self.metadata {
            let encoded =
                serde_json::to_string(&json!(metadata)).context("failed to encode metadata")?;
            form = form.text("metadata", encoded);
        }
        if self.require_signed_urls {
            form = form.text("requireSignedURLs", "true");
        }
        Ok(form)
    }
}

fn truncate(text: &str, max: usize) -> &str {
    match text.char_indices().nth(max) {
        Some((index, _)) => &text[..index],
        None => text,
    }
}
