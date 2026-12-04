use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const CONFIG_FILE: &str = "config.toml";
pub const SECRETS_DIR: &str = "secrets";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub port: u16,
    pub output_dir: PathBuf,
    pub clip_count: usize,
    pub min_clip_seconds: f64,
    pub max_clip_seconds: f64,
    pub ai: AiConfig,
    pub video: VideoConfig,
    pub download: DownloadConfig,
    pub tools: ToolsConfig,
    pub youtube: YoutubeConfig,
    pub instagram: InstagramConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiConfig {
    /// "claude", "ollama" or "auto" (Claude first, Ollama if Claude fails)
    pub provider: String,
    pub claude_command: String,
    pub claude_model: String,
    pub ollama_url: String,
    pub ollama_model: String,
    pub ollama_num_ctx: u32,
    pub timeout_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct VideoConfig {
    /// "crop" = fill 9:16 by cropping the center, "blur" = whole frame over a blurred background
    pub layout: String,
    pub captions: bool,
    pub caption_uppercase: bool,
    pub caption_words_per_line: usize,
    pub caption_font: String,
    pub caption_font_size: u32,
    pub crf: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct DownloadConfig {
    /// "sections" = download only the parts of the video that become reels (saves bandwidth),
    /// "full" = download the whole video once
    pub mode: String,
    /// highest source resolution to download (360, 480, 720, 1080, 1440, 2160)
    pub max_height: u32,
    /// yt-dlp speed limit, e.g. "500K", "2M"; empty = unlimited
    pub rate_limit: String,
    /// parallel connections per download (1 = gentle, 4-8 = faster but bursty)
    pub concurrent_fragments: u32,
    pub retries: u32,
    /// keep downloaded source video after reels are rendered
    pub keep_source: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ToolsConfig {
    pub yt_dlp: String,
    pub ffmpeg: String,
    pub yt_dlp_extra_args: Vec<String>,
    pub preferred_languages: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct YoutubeConfig {
    /// Secret: only from env var YOUTUBE_CLIENT_ID (or .env), never from config.toml.
    #[serde(skip)]
    pub client_id: String,
    /// Secret: only from env var YOUTUBE_CLIENT_SECRET (or .env), never from config.toml.
    #[serde(skip)]
    pub client_secret: String,
    pub privacy_status: String,
    pub category_id: String,
    pub add_shorts_tag: bool,
    pub credit_source: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct InstagramConfig {
    /// Secret: only from env var INSTAGRAM_USER_ID (or .env), never from config.toml.
    #[serde(skip)]
    pub ig_user_id: String,
    /// Secret: only from env var INSTAGRAM_ACCESS_TOKEN (or .env), never from config.toml.
    #[serde(skip)]
    pub access_token: String,
    pub graph_version: String,
    pub share_to_feed: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            port: 8787,
            output_dir: PathBuf::from("output"),
            clip_count: 10,
            min_clip_seconds: 20.0,
            max_clip_seconds: 60.0,
            ai: AiConfig::default(),
            video: VideoConfig::default(),
            download: DownloadConfig::default(),
            tools: ToolsConfig::default(),
            youtube: YoutubeConfig::default(),
            instagram: InstagramConfig::default(),
        }
    }
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            provider: "claude".into(),
            claude_command: "claude".into(),
            claude_model: String::new(),
            ollama_url: "http://localhost:11434".into(),
            ollama_model: "qwen2.5:14b".into(),
            ollama_num_ctx: 32768,
            timeout_secs: 900,
        }
    }
}

impl Default for VideoConfig {
    fn default() -> Self {
        Self {
            layout: "crop".into(),
            captions: true,
            caption_uppercase: true,
            caption_words_per_line: 3,
            caption_font: "Arial".into(),
            caption_font_size: 84,
            crf: 20,
        }
    }
}

impl Default for DownloadConfig {
    fn default() -> Self {
        Self {
            mode: "sections".into(),
            max_height: 1080,
            rate_limit: String::new(),
            concurrent_fragments: 1,
            retries: 10,
            keep_source: true,
        }
    }
}

impl Default for ToolsConfig {
    fn default() -> Self {
        Self {
            yt_dlp: "yt-dlp".into(),
            ffmpeg: "ffmpeg".into(),
            yt_dlp_extra_args: vec![],
            preferred_languages: vec!["en".into()],
        }
    }
}

impl Default for YoutubeConfig {
    fn default() -> Self {
        Self {
            client_id: String::new(),
            client_secret: String::new(),
            privacy_status: "public".into(),
            category_id: "22".into(),
            add_shorts_tag: true,
            credit_source: true,
        }
    }
}

impl Default for InstagramConfig {
    fn default() -> Self {
        Self {
            ig_user_id: String::new(),
            access_token: String::new(),
            graph_version: "v23.0".into(),
            share_to_feed: true,
        }
    }
}

const TEMPLATE: &str = r#"# ===== Reel Maker settings =====
# Edit this file with Notepad. Changes apply to the next job / upload (port needs a restart).

port = 8787
output_dir = "output"          # where reels are saved
clip_count = 10                # default number of reels per video
min_clip_seconds = 20
max_clip_seconds = 60

[ai]
provider = "claude"            # "claude" (uses your Claude Code subscription), "ollama" (offline), or "auto"
claude_command = "claude"
claude_model = ""              # empty = Claude Code default. e.g. "sonnet" or "opus"
ollama_url = "http://localhost:11434"
ollama_model = "qwen2.5:14b"   # run:  ollama pull qwen2.5:14b
ollama_num_ctx = 32768
timeout_secs = 900

[video]
layout = "crop"                # "crop" (fill screen, cut sides) or "blur" (full frame on blurred background)
captions = true
caption_uppercase = true
caption_words_per_line = 3
caption_font = "Arial"
caption_font_size = 84
crf = 20                       # quality: lower = better/bigger (18-24)

[download]
mode = "sections"              # "sections" = only download the reel parts (saves data), "full" = whole video
max_height = 1080              # max source resolution: 360, 480, 720, 1080, 1440, 2160
rate_limit = ""                # speed cap, e.g. "500K", "2M" (MB/s). Empty = unlimited
concurrent_fragments = 1       # parallel connections (1 = gentle on your network, 4-8 = faster)
retries = 10
keep_source = true             # keep downloaded source video after making reels

[tools]
yt_dlp = "yt-dlp"
ffmpeg = "ffmpeg"
yt_dlp_extra_args = []         # e.g. ["--cookies-from-browser", "chrome"] if YouTube blocks downloads
preferred_languages = ["en"]

[youtube]
# See SETUP.md -> "YouTube auto-upload"
# Credentials are NOT read from this file: set YOUTUBE_CLIENT_ID / YOUTUBE_CLIENT_SECRET in .env
privacy_status = "public"      # "public", "unlisted" or "private"
category_id = "22"             # 22 = People & Blogs, 27 = Education, 24 = Entertainment
add_shorts_tag = true
credit_source = true           # adds "Source: <original video>" to the description

[instagram]
# See SETUP.md -> "Instagram auto-upload"
# Credentials are NOT read from this file: set INSTAGRAM_USER_ID / INSTAGRAM_ACCESS_TOKEN in .env
graph_version = "v23.0"
share_to_feed = true
"#;

/// Load config.toml from the current folder, creating a commented template on first run.
pub fn load() -> Result<Config> {
    let path = PathBuf::from(CONFIG_FILE);
    if !path.exists() {
        std::fs::write(&path, TEMPLATE).context("could not create config.toml")?;
    }
    let text = std::fs::read_to_string(&path).context("could not read config.toml")?;
    let mut cfg: Config = toml::from_str(&text).context("config.toml has a mistake")?;
    apply_env_secrets(&mut cfg);
    Ok(cfg)
}

/// Local file with secrets as KEY=VALUE lines. Never committed (see .gitignore / .env.example).
pub const ENV_FILE: &str = ".env";

/// Environment variable -> secret config field. Secrets are only ever read from the
/// environment (or `.env`), never from config.toml, so config.toml is safe to commit.
const SECRET_ENV_VARS: &[&str] = &[
    "YOUTUBE_CLIENT_ID",
    "YOUTUBE_CLIENT_SECRET",
    "INSTAGRAM_USER_ID",
    "INSTAGRAM_ACCESS_TOKEN",
];

/// Read `.env` (if present) without touching the process environment.
/// Real environment variables win over `.env` entries.
fn read_env_file() -> std::collections::HashMap<String, String> {
    let mut out = std::collections::HashMap::new();
    let Ok(text) = std::fs::read_to_string(ENV_FILE) else { return out };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line);
        let Some((k, v)) = line.split_once('=') else { continue };
        let v = v.trim();
        let v = if v.len() >= 2
            && ((v.starts_with('"') && v.ends_with('"')) || (v.starts_with('\'') && v.ends_with('\'')))
        {
            &v[1..v.len() - 1]
        } else {
            v
        };
        out.insert(k.trim().to_string(), v.to_string());
    }
    out
}

fn apply_env_secrets(cfg: &mut Config) {
    let file = read_env_file();
    for key in SECRET_ENV_VARS {
        let val = std::env::var(key).ok().or_else(|| file.get(*key).cloned());
        let Some(val) = val.map(|v| v.trim().to_string()).filter(|v| !v.is_empty()) else { continue };
        match *key {
            "YOUTUBE_CLIENT_ID" => cfg.youtube.client_id = val,
            "YOUTUBE_CLIENT_SECRET" => cfg.youtube.client_secret = val,
            "INSTAGRAM_USER_ID" => cfg.instagram.ig_user_id = val,
            "INSTAGRAM_ACCESS_TOKEN" => cfg.instagram.access_token = val,
            _ => {}
        }
    }
}

/// Settings the web UI may read and change. Secrets (tokens, client ids) are deliberately excluded.
pub const EDITABLE: &[&str] = &[
    "clip_count",
    "min_clip_seconds",
    "max_clip_seconds",
    "ai.provider",
    "ai.claude_model",
    "ai.ollama_model",
    "video.layout",
    "video.captions",
    "video.caption_uppercase",
    "video.caption_words_per_line",
    "video.caption_font_size",
    "video.crf",
    "download.mode",
    "download.max_height",
    "download.rate_limit",
    "download.concurrent_fragments",
    "download.retries",
    "download.keep_source",
    "youtube.privacy_status",
    "youtube.category_id",
    "youtube.add_shorts_tag",
    "youtube.credit_source",
    "instagram.share_to_feed",
];

/// Current values of the editable settings as {"download.mode": "sections", ...}.
pub fn settings_json(cfg: &Config) -> serde_json::Value {
    let all = serde_json::to_value(cfg).unwrap_or_default();
    let mut out = serde_json::Map::new();
    for key in EDITABLE {
        let pointer = format!("/{}", key.replace('.', "/"));
        out.insert(key.to_string(), all.pointer(&pointer).cloned().unwrap_or_default());
    }
    serde_json::Value::Object(out)
}

/// Update config.toml in place (keeping its comments), validate, and return the new config.
pub fn save_settings(updates: &serde_json::Map<String, serde_json::Value>) -> Result<Config> {
    use serde_json::Value as J;
    let path = PathBuf::from(CONFIG_FILE);
    load()?; // make sure the file exists
    let text = std::fs::read_to_string(&path)?;
    let mut doc: toml_edit::DocumentMut = text.parse().context("config.toml has a mistake")?;
    for (key, val) in updates {
        if !EDITABLE.contains(&key.as_str()) {
            anyhow::bail!("Setting '{key}' can't be changed from the app");
        }
        let item = match val {
            J::Bool(b) => toml_edit::value(*b),
            J::Number(n) if n.is_i64() => toml_edit::value(n.as_i64().unwrap_or(0)),
            J::Number(n) => toml_edit::value(n.as_f64().unwrap_or(0.0)),
            J::String(s) => toml_edit::value(s.trim().to_string()),
            _ => anyhow::bail!("Bad value for '{key}'"),
        };
        match key.split_once('.') {
            None => doc[key.as_str()] = item,
            Some((table, field)) => {
                if doc.get(table).is_none() {
                    doc[table] = toml_edit::table();
                }
                // keep any trailing comment on the line
                let old_decor = doc[table].get(field).and_then(|i| i.as_value()).map(|v| v.decor().clone());
                doc[table][field] = item;
                if let (Some(decor), Some(v)) = (old_decor, doc[table][field].as_value_mut()) {
                    *v.decor_mut() = decor;
                }
            }
        }
    }
    let new_text = doc.to_string();
    let mut cfg: Config = toml::from_str(&new_text).context("Those settings are not valid")?;
    apply_env_secrets(&mut cfg);
    if cfg.min_clip_seconds < 5.0 || cfg.max_clip_seconds <= cfg.min_clip_seconds {
        anyhow::bail!("Clip length: minimum must be at least 5s and smaller than the maximum");
    }
    std::fs::write(&path, new_text)?;
    Ok(cfg)
}

pub fn secrets_path(file: &str) -> PathBuf {
    let dir = PathBuf::from(SECRETS_DIR);
    let _ = std::fs::create_dir_all(&dir);
    dir.join(file)
}
