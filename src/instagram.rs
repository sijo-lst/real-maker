//! Instagram Reels publishing via the Instagram Graph API (Facebook Login for Business),
//! using Meta's resumable upload so the video goes straight from this PC — no web server needed.

use crate::config::Config;
use anyhow::{anyhow, bail, Result};
use serde_json::Value;
use std::path::Path;
use std::time::Duration;

pub fn is_configured(cfg: &Config) -> bool {
    !cfg.instagram.ig_user_id.trim().is_empty() && !cfg.instagram.access_token.trim().is_empty()
}

fn err_msg(v: &Value) -> String {
    v["error"]["message"]
        .as_str()
        .map(String::from)
        .unwrap_or_else(|| v.to_string())
}

/// Publish a reel; returns its permalink (or media id if the permalink lookup fails).
pub async fn publish_reel(cfg: &Config, file: &Path, caption: &str, log: &(dyn Fn(String) + Send + Sync)) -> Result<String> {
    if !is_configured(cfg) {
        bail!("Set INSTAGRAM_USER_ID and INSTAGRAM_ACCESS_TOKEN in .env (or the environment) (see SETUP.md)");
    }
    let ig = &cfg.instagram;
    let token = ig.access_token.trim();
    let user = ig.ig_user_id.trim();
    let graph = format!("https://graph.facebook.com/{}", ig.graph_version);
    let client = reqwest::Client::builder().timeout(Duration::from_secs(900)).build()?;

    // 1) create a resumable REELS container
    let share = if ig.share_to_feed { "true" } else { "false" };
    let v: Value = client
        .post(format!("{graph}/{user}/media"))
        .form(&[
            ("media_type", "REELS"),
            ("upload_type", "resumable"),
            ("caption", caption),
            ("share_to_feed", share),
            ("access_token", token),
        ])
        .send()
        .await?
        .json()
        .await?;
    let container = v["id"]
        .as_str()
        .ok_or_else(|| anyhow!("Instagram refused to create the reel: {}", err_msg(&v)))?
        .to_string();
    let upload_uri = v["uri"].as_str().map(String::from).unwrap_or_else(|| {
        format!("https://rupload.facebook.com/ig-api-upload/{}/{container}", ig.graph_version)
    });

    // 2) send the file bytes
    log("Instagram: uploading video file…".into());
    let bytes = tokio::fs::read(file).await?;
    let size = bytes.len();
    let v: Value = client
        .post(&upload_uri)
        .header("Authorization", format!("OAuth {token}"))
        .header("offset", "0")
        .header("file_size", size.to_string())
        .body(bytes)
        .send()
        .await?
        .json()
        .await
        .unwrap_or(Value::Null);
    if v["success"].as_bool() != Some(true) {
        bail!("Instagram file upload failed: {}", err_msg(&v));
    }

    // 3) wait for Instagram to process the video
    log("Instagram: waiting for processing…".into());
    let mut ready = false;
    for _ in 0..90 {
        tokio::time::sleep(Duration::from_secs(5)).await;
        let v: Value = client
            .get(format!("{graph}/{container}"))
            .query(&[("fields", "status_code,status"), ("access_token", token)])
            .send()
            .await?
            .json()
            .await?;
        match v["status_code"].as_str().unwrap_or("") {
            "FINISHED" => {
                ready = true;
                break;
            }
            "ERROR" | "EXPIRED" => bail!(
                "Instagram could not process the video: {}",
                v["status"].as_str().unwrap_or("unknown error")
            ),
            _ => {}
        }
    }
    if !ready {
        bail!("Instagram is still processing after 7.5 minutes; try again later");
    }

    // 4) publish
    let v: Value = client
        .post(format!("{graph}/{user}/media_publish"))
        .form(&[("creation_id", container.as_str()), ("access_token", token)])
        .send()
        .await?
        .json()
        .await?;
    let media_id = v["id"]
        .as_str()
        .ok_or_else(|| anyhow!("Instagram publish failed: {}", err_msg(&v)))?
        .to_string();

    let link: Option<String> = async {
        let v: Value = client
            .get(format!("{graph}/{media_id}"))
            .query(&[("fields", "permalink"), ("access_token", token)])
            .send()
            .await
            .ok()?
            .json()
            .await
            .ok()?;
        v["permalink"].as_str().map(String::from)
    }
    .await;
    Ok(link.unwrap_or(media_id))
}
