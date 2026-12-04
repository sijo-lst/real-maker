//! YouTube Shorts upload via the free YouTube Data API v3 (OAuth "Desktop app" client).

use crate::config::{self, Config};
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::Path;
use std::sync::Mutex;

const TOKEN_FILE: &str = "youtube_token.json";
const SCOPE: &str = "https://www.googleapis.com/auth/youtube.upload";

static OAUTH_STATE: Mutex<Option<String>> = Mutex::new(None);

#[derive(Serialize, Deserialize)]
struct Token {
    access_token: String,
    refresh_token: String,
    expires_at: i64,
}

pub fn is_configured(cfg: &Config) -> bool {
    !cfg.youtube.client_id.trim().is_empty() && !cfg.youtube.client_secret.trim().is_empty()
}

pub fn is_connected() -> bool {
    config::secrets_path(TOKEN_FILE).exists()
}

fn redirect_uri(cfg: &Config) -> String {
    format!("http://127.0.0.1:{}/oauth/youtube/callback", cfg.port)
}

pub fn auth_url(cfg: &Config) -> Result<String> {
    if !is_configured(cfg) {
        bail!("Set YOUTUBE_CLIENT_ID and YOUTUBE_CLIENT_SECRET in .env (or the environment) first (see SETUP.md)");
    }
    let state = format!("{:x}", chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0));
    *OAUTH_STATE.lock().unwrap() = Some(state.clone());
    let url = reqwest::Url::parse_with_params(
        "https://accounts.google.com/o/oauth2/v2/auth",
        &[
            ("client_id", cfg.youtube.client_id.trim()),
            ("redirect_uri", &redirect_uri(cfg)),
            ("response_type", "code"),
            ("scope", SCOPE),
            ("access_type", "offline"),
            ("prompt", "consent"),
            ("state", &state),
        ],
    )?;
    Ok(url.to_string())
}

pub async fn exchange_code(cfg: &Config, code: &str, state: &str) -> Result<()> {
    let expected = OAUTH_STATE.lock().unwrap().take();
    if expected.as_deref() != Some(state) {
        bail!("Login link expired. Click 'Connect YouTube' again.");
    }
    let v: Value = reqwest::Client::new()
        .post("https://oauth2.googleapis.com/token")
        .form(&[
            ("code", code),
            ("client_id", cfg.youtube.client_id.trim()),
            ("client_secret", cfg.youtube.client_secret.trim()),
            ("redirect_uri", &redirect_uri(cfg)),
            ("grant_type", "authorization_code"),
        ])
        .send()
        .await?
        .json()
        .await?;
    let access = v["access_token"]
        .as_str()
        .ok_or_else(|| anyhow!("Google refused the login: {v}"))?;
    let refresh = v["refresh_token"]
        .as_str()
        .ok_or_else(|| anyhow!("Google did not return a refresh token: {v}"))?;
    save(&Token {
        access_token: access.into(),
        refresh_token: refresh.into(),
        expires_at: chrono::Utc::now().timestamp() + v["expires_in"].as_i64().unwrap_or(3600),
    })
}

fn save(t: &Token) -> Result<()> {
    std::fs::write(config::secrets_path(TOKEN_FILE), serde_json::to_string_pretty(t)?)?;
    Ok(())
}

async fn access_token(cfg: &Config) -> Result<String> {
    let text = std::fs::read_to_string(config::secrets_path(TOKEN_FILE))
        .context("YouTube is not connected. Click 'Connect YouTube' in the app first.")?;
    let mut t: Token = serde_json::from_str(&text)?;
    if chrono::Utc::now().timestamp() < t.expires_at - 120 {
        return Ok(t.access_token);
    }
    let v: Value = reqwest::Client::new()
        .post("https://oauth2.googleapis.com/token")
        .form(&[
            ("client_id", cfg.youtube.client_id.trim()),
            ("client_secret", cfg.youtube.client_secret.trim()),
            ("refresh_token", t.refresh_token.as_str()),
            ("grant_type", "refresh_token"),
        ])
        .send()
        .await?
        .json()
        .await?;
    let access = v["access_token"].as_str().ok_or_else(|| {
        anyhow!("YouTube login expired — click 'Connect YouTube' again. Details: {v}")
    })?;
    t.access_token = access.into();
    t.expires_at = chrono::Utc::now().timestamp() + v["expires_in"].as_i64().unwrap_or(3600);
    if let Some(r) = v["refresh_token"].as_str() {
        t.refresh_token = r.into();
    }
    save(&t)?;
    Ok(t.access_token)
}

/// Upload a video; returns the new video id.
pub async fn upload(cfg: &Config, file: &Path, title: &str, description: &str, tags: &[String]) -> Result<String> {
    let token = access_token(cfg).await?;
    let bytes = tokio::fs::read(file).await?;
    let meta = json!({
        "snippet": {
            "title": title,
            "description": description,
            "tags": tags,
            "categoryId": cfg.youtube.category_id,
        },
        "status": {
            "privacyStatus": cfg.youtube.privacy_status,
            "selfDeclaredMadeForKids": false,
        }
    });
    let client = reqwest::Client::new();
    let init = client
        .post("https://www.googleapis.com/upload/youtube/v3/videos?uploadType=resumable&part=snippet,status")
        .bearer_auth(&token)
        .header("X-Upload-Content-Type", "video/mp4")
        .header("X-Upload-Content-Length", bytes.len().to_string())
        .json(&meta)
        .send()
        .await?;
    if !init.status().is_success() {
        let body = init.text().await.unwrap_or_default();
        bail!("YouTube rejected the upload: {}", crate::util::tail(&body, 600));
    }
    let location = init
        .headers()
        .get("location")
        .and_then(|h| h.to_str().ok())
        .ok_or_else(|| anyhow!("YouTube did not return an upload URL"))?
        .to_string();
    let resp = client
        .put(&location)
        .bearer_auth(&token)
        .header("Content-Type", "video/mp4")
        .body(bytes)
        .send()
        .await?;
    let status = resp.status();
    let v: Value = resp.json().await.unwrap_or(Value::Null);
    if !status.is_success() {
        bail!("YouTube upload failed: {}", v["error"]["message"].as_str().unwrap_or(&v.to_string()));
    }
    v["id"]
        .as_str()
        .map(String::from)
        .ok_or_else(|| anyhow!("YouTube upload finished without a video id"))
}
