//! Local web UI (http://127.0.0.1:8787). Binds to localhost only — nothing is exposed to the internet.

use crate::{
    config::{self, Config},
    downloads::{self, DownloadRequest, Downloads},
    instagram,
    pipeline::{self, JobRequest, Jobs, Platform},
    transcript, video, youtube,
};
use anyhow::Result;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
    Json, Router,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use tower_http::services::ServeDir;

const INDEX: &str = include_str!("../web/index.html");

#[derive(Clone)]
struct AppState {
    jobs: Jobs,
    downloads: Downloads,
}

struct AppError(anyhow::Error);
impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        (StatusCode::BAD_REQUEST, Json(json!({ "error": format!("{:#}", self.0) }))).into_response()
    }
}
impl<E: Into<anyhow::Error>> From<E> for AppError {
    fn from(e: E) -> Self {
        AppError(e.into())
    }
}
type ApiResult<T> = std::result::Result<T, AppError>;

pub async fn serve(cfg: Config, open_browser: bool) -> Result<()> {
    std::fs::create_dir_all(&cfg.output_dir)?;
    let state = AppState { jobs: pipeline::load_history(&cfg), downloads: downloads::load(&cfg) };
    let app = Router::new()
        .route("/", get(|| async { Html(INDEX) }))
        .route("/api/status", get(status))
        .route("/api/jobs", get(list_jobs).post(create_job))
        .route("/api/jobs/:id", get(get_job))
        .route("/api/jobs/:id/clips/:idx/upload", post(upload))
        .route("/api/formats", get(formats))
        .route("/api/settings", get(get_settings).post(save_settings))
        .route("/api/downloads", get(list_downloads).post(start_download))
        .route("/oauth/youtube/start", get(yt_start))
        .route("/oauth/youtube/callback", get(yt_callback))
        .nest_service("/files", ServeDir::new(&cfg.output_dir))
        .with_state(state);

    let addr = format!("127.0.0.1:{}", cfg.port);
    let listener = tokio::net::TcpListener::bind(&addr).await.map_err(|e| {
        anyhow::anyhow!("Port {} is busy ({e}). Is Reel Maker already running? Close it or change 'port' in config.toml", cfg.port)
    })?;
    let url = format!("http://{addr}");
    println!("\n  Reel Maker is running at {url}\n  Keep this window open. Close it to stop.\n");
    if open_browser {
        let _ = open::that(&url);
    }
    axum::serve(listener, app).await?;
    Ok(())
}

async fn status() -> ApiResult<Json<Value>> {
    let cfg = config::load()?;
    Ok(Json(json!({
        "provider": cfg.ai.provider,
        "ollama_model": cfg.ai.ollama_model,
        "clip_count": cfg.clip_count,
        "min_clip_seconds": cfg.min_clip_seconds,
        "max_clip_seconds": cfg.max_clip_seconds,
        "youtube_configured": youtube::is_configured(&cfg),
        "youtube_connected": youtube::is_connected(),
        "instagram_configured": instagram::is_configured(&cfg),
        "output_dir": std::fs::canonicalize(&cfg.output_dir)
            .map(|p| p.to_string_lossy().trim_start_matches(r"\?\").to_string())
            .unwrap_or_else(|_| cfg.output_dir.to_string_lossy().to_string()),
        "download": {
            "mode": cfg.download.mode,
            "max_height": cfg.download.max_height,
            "rate_limit": cfg.download.rate_limit,
            "concurrent_fragments": cfg.download.concurrent_fragments,
        },
    })))
}

async fn list_jobs(State(s): State<AppState>) -> Json<Value> {
    let m = s.jobs.lock().unwrap();
    let mut list: Vec<Value> = m
        .values()
        .map(|j| {
            json!({
                "id": j.id, "status": j.status, "title": j.video.title,
                "url": j.url, "clips": j.clips.len(), "created": j.created
            })
        })
        .collect();
    list.sort_by(|a, b| b["id"].as_str().cmp(&a["id"].as_str()));
    Json(Value::Array(list))
}

async fn create_job(State(s): State<AppState>, Json(req): Json<JobRequest>) -> ApiResult<Json<Value>> {
    let cfg = config::load()?;
    if req.auto_youtube && !youtube::is_connected() {
        return Err(anyhow::anyhow!("Auto-upload to YouTube is on, but YouTube isn't connected yet").into());
    }
    if req.auto_instagram && !instagram::is_configured(&cfg) {
        return Err(anyhow::anyhow!("Auto-upload to Instagram is on, but Instagram isn't set up (INSTAGRAM_USER_ID / INSTAGRAM_ACCESS_TOKEN in .env)").into());
    }
    let id = pipeline::create_job(&cfg, &s.jobs, &req)?;
    tokio::spawn(pipeline::run_job(s.jobs.clone(), id.clone(), req));
    Ok(Json(json!({ "id": id })))
}

async fn get_job(State(s): State<AppState>, Path(id): Path<String>) -> ApiResult<Json<Value>> {
    let m = s.jobs.lock().unwrap();
    let j = m.get(&id).ok_or_else(|| anyhow::anyhow!("job not found"))?;
    Ok(Json(serde_json::to_value(j)?))
}

#[derive(Deserialize)]
struct UploadReq {
    platform: Platform,
}

async fn upload(
    State(s): State<AppState>,
    Path((id, idx)): Path<(String, usize)>,
    Json(req): Json<UploadReq>,
) -> ApiResult<Json<Value>> {
    tokio::spawn(pipeline::upload_clip(s.jobs.clone(), id, idx, req.platform));
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct FormatsQuery {
    url: String,
}

/// Video details + available download formats with estimated sizes.
async fn formats(Query(q): Query<FormatsQuery>) -> ApiResult<Json<Value>> {
    if !q.url.contains("youtu") {
        return Err(anyhow::anyhow!("Please paste a YouTube video link").into());
    }
    let cfg = config::load()?;
    let (info, raw) = transcript::fetch_info(&cfg, q.url.trim()).await?;
    let has_captions = transcript::choose_lang(&raw, &cfg.tools.preferred_languages);
    Ok(Json(json!({
        "title": info.title,
        "channel": info.channel,
        "duration": info.duration,
        "thumbnail": raw["thumbnail"],
        "url": info.url,
        "captions": has_captions.map(|(l, auto)| json!({ "lang": l, "auto": auto })),
        "formats": video::list_formats(&raw),
    })))
}

async fn get_settings() -> ApiResult<Json<Value>> {
    Ok(Json(config::settings_json(&config::load()?)))
}

async fn save_settings(Json(body): Json<serde_json::Map<String, Value>>) -> ApiResult<Json<Value>> {
    let cfg = config::save_settings(&body)?;
    Ok(Json(config::settings_json(&cfg)))
}

async fn list_downloads(State(s): State<AppState>) -> Json<Value> {
    Json(serde_json::to_value(&*s.downloads.lock().unwrap()).unwrap_or_default())
}

async fn start_download(State(s): State<AppState>, Json(req): Json<DownloadRequest>) -> ApiResult<Json<Value>> {
    let cfg = config::load()?;
    let id = downloads::start(&cfg, &s.downloads, &req)?;
    tokio::spawn(downloads::run(s.downloads.clone(), id.clone(), req));
    Ok(Json(json!({ "id": id })))
}

async fn yt_start() -> Response {
    match config::load().and_then(|c| youtube::auth_url(&c)) {
        Ok(url) => Redirect::to(&url).into_response(),
        Err(e) => page("YouTube setup needed", &format!("{e:#}")).into_response(),
    }
}

async fn yt_callback(Query(q): Query<HashMap<String, String>>) -> Html<String> {
    if let Some(err) = q.get("error") {
        return page("YouTube connection cancelled", err);
    }
    let code = q.get("code").cloned().unwrap_or_default();
    let state = q.get("state").cloned().unwrap_or_default();
    let res = match config::load() {
        Ok(cfg) => youtube::exchange_code(&cfg, &code, &state).await,
        Err(e) => Err(e),
    };
    match res {
        Ok(()) => page("YouTube connected ✅", "You can close this tab and go back to Reel Maker."),
        Err(e) => page("YouTube connection failed", &format!("{e:#}")),
    }
}

fn page(title: &str, body: &str) -> Html<String> {
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    Html(format!(
        "<!doctype html><meta charset=utf-8><title>{t}</title><body style=\"font-family:system-ui;background:#0f1115;color:#e8e8ea;padding:48px\"><h2>{t}</h2><p>{b}</p><p><a style=\"color:#ff5a5f\" href=\"/\">Back to Reel Maker</a></p>",
        t = esc(title),
        b = esc(body)
    ))
}
