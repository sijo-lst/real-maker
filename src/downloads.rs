//! "Download Video" tab: save a YouTube video (or its audio) in a chosen format, with live progress.

use crate::{
    config::{self, Config},
    util, video,
};
use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DownloadState {
    pub id: String,
    pub url: String,
    pub title: String,
    pub format: String,
    pub format_label: String,
    pub status: String, // running, done, error
    pub percent: f64,
    pub speed: String,
    pub eta: String,
    pub total: String,
    pub file_name: String,
    pub error: String,
    pub created: String,
}

pub type Downloads = Arc<Mutex<Vec<DownloadState>>>;

#[derive(Debug, Clone, Deserialize)]
pub struct DownloadRequest {
    pub url: String,
    pub format: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub title: String,
}

/// Extract the 11-character YouTube id from common URL shapes.
fn video_id(url: &str) -> Option<String> {
    let after = if let Some(p) = url.find("v=") {
        &url[p + 2..]
    } else if let Some(p) = url.find("youtu.be/") {
        &url[p + 9..]
    } else if let Some(p) = url.find("/shorts/") {
        &url[p + 8..]
    } else {
        return None;
    };
    let id: String = after.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    (id.len() == 11).then_some(id)
}

pub fn downloads_dir(cfg: &Config) -> PathBuf {
    cfg.output_dir.join("downloads")
}

fn persist(cfg: &Config, list: &[DownloadState]) {
    let dir = downloads_dir(cfg);
    let _ = std::fs::create_dir_all(&dir);
    if let Ok(s) = serde_json::to_string_pretty(list) {
        let _ = std::fs::write(dir.join("downloads.json"), s);
    }
}

pub fn load(cfg: &Config) -> Downloads {
    let mut list: Vec<DownloadState> = std::fs::read_to_string(downloads_dir(cfg).join("downloads.json"))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    for d in list.iter_mut().filter(|d| d.status == "running") {
        d.status = "error".into();
        d.error = "Interrupted (app was closed) — start it again".into();
    }
    Arc::new(Mutex::new(list))
}

fn update(cfg: &Config, dls: &Downloads, id: &str, f: impl FnOnce(&mut DownloadState)) {
    let mut list = dls.lock().unwrap();
    if let Some(d) = list.iter_mut().find(|d| d.id == id) {
        f(d);
    }
    persist(cfg, &list);
}

pub fn start(cfg: &Config, dls: &Downloads, req: &DownloadRequest) -> Result<String> {
    if !req.url.contains("youtu") {
        bail!("Please paste a YouTube video link");
    }
    let valid = req.format == "a-m4a"
        || req.format == "a-mp3"
        || req.format.strip_prefix('v').and_then(|h| h.parse::<u32>().ok()).is_some();
    if !valid {
        bail!("Unknown format");
    }
    let id = format!("dl-{}", chrono::Local::now().format("%Y%m%d-%H%M%S%3f"));
    let st = DownloadState {
        id: id.clone(),
        url: req.url.trim().into(),
        title: req.title.clone(),
        format: req.format.clone(),
        format_label: if req.label.is_empty() { req.format.clone() } else { req.label.clone() },
        status: "running".into(),
        created: chrono::Local::now().to_rfc3339(),
        ..Default::default()
    };
    let mut list = dls.lock().unwrap();
    list.insert(0, st);
    persist(cfg, &list);
    Ok(id)
}

pub async fn run(dls: Downloads, id: String, req: DownloadRequest) {
    let Ok(cfg) = config::load() else { return };
    let res = run_inner(&cfg, &dls, &id, &req).await;
    if let Err(e) = res {
        update(&cfg, &dls, &id, |d| {
            d.status = "error".into();
            d.error = format!("{e:#}");
        });
    }
}

async fn run_inner(cfg: &Config, dls: &Downloads, id: &str, req: &DownloadRequest) -> Result<()> {
    let dir = downloads_dir(cfg);
    std::fs::create_dir_all(&dir)?;
    let mut c = video::download_cmd(cfg);
    let suffix = match req.format.as_str() {
        "a-m4a" => {
            c.arg("-f").arg("ba[ext=m4a]/ba").arg("-x").arg("--audio-format").arg("m4a");
            "audio".to_string()
        }
        "a-mp3" => {
            c.arg("-f").arg("ba").arg("-x").arg("--audio-format").arg("mp3").arg("--audio-quality").arg("0");
            "audio".to_string()
        }
        v => {
            let h: u32 = v.trim_start_matches('v').parse()?;
            c.arg("-f").arg(video::video_selector(h)).arg("--merge-output-format").arg("mp4");
            format!("{h}p")
        }
    };
    c.arg("--no-simulate")
        .arg("--print")
        .arg("video:[TITLE]%(title)s")
        .arg("--print")
        .arg("after_move:[FILE]%(filepath)s")
        .arg("-o")
        .arg(dir.join(format!("%(title).80B [%(id)s] {suffix}.%(ext)s")))
        .arg(&req.url);

    let last = Mutex::new(Instant::now() - Duration::from_secs(5));
    let file = Mutex::new(String::new());
    util::run_streaming(c, "yt-dlp (download)", |line| {
        if let Some(t) = line.strip_prefix("[TITLE]") {
            let t = t.to_string();
            update(cfg, dls, id, |d| d.title = t);
        } else if let Some(f) = line.strip_prefix("[FILE]") {
            *file.lock().unwrap() = f.to_string();
        } else if let Some(p) = video::parse_progress(line) {
            let mut l = last.lock().unwrap();
            if l.elapsed() >= Duration::from_millis(700) || p.percent >= 100.0 {
                *l = Instant::now();
                update(cfg, dls, id, |d| {
                    d.percent = p.percent;
                    d.speed = p.speed.clone();
                    d.eta = p.eta.clone();
                    d.total = p.total.clone();
                });
            }
        }
    })
    .await?;
    let path = PathBuf::from(file.into_inner().unwrap());
    let reported = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .filter(|n| dir.join(n).exists());
    // Fallback: find the file by its "[video-id] quality." marker.
    let name = match reported {
        Some(n) => n,
        None => {
            let vid = video_id(&req.url);
            let marker = format!("] {suffix}.");
            std::fs::read_dir(&dir)?
                .flatten()
                .filter_map(|e| e.file_name().to_str().map(String::from))
                .filter(|n| n.contains(&marker) && vid.as_deref().map(|v| n.contains(&format!("[{v}]"))).unwrap_or(true))
                .filter(|n| !n.ends_with(".part") && !n.ends_with(".json"))
                .max_by_key(|n| std::fs::metadata(dir.join(n)).and_then(|m| m.modified()).ok())
                .ok_or_else(|| anyhow::anyhow!("Download finished but the file could not be found"))?
        }
    };
    update(cfg, dls, id, |d| {
        d.status = "done".into();
        d.percent = 100.0;
        d.eta.clear();
        d.speed.clear();
        d.file_name = name;
    });
    Ok(())
}
