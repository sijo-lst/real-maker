//! The automated agent: URL + channel goal -> transcript -> AI picks -> rendered reels -> uploads.

use crate::{
    config::{self, Config},
    instagram, llm,
    llm::ClipIdea,
    transcript::{self, VideoInfo, Word},
    util, video, youtube,
};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub type Jobs = Arc<Mutex<HashMap<String, JobState>>>;

#[derive(Debug, Clone, Deserialize)]
pub struct JobRequest {
    pub url: String,
    pub goal: String,
    #[serde(default)]
    pub count: Option<usize>,
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub auto_youtube: bool,
    #[serde(default)]
    pub auto_instagram: bool,
    /// source resolution to download (overrides download.max_height)
    #[serde(default)]
    pub quality: Option<u32>,
    /// "sections" or "full" (overrides download.mode)
    #[serde(default)]
    pub download_mode: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UploadState {
    pub status: String, // "", "uploading", "done", "error"
    pub message: String,
    pub link: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClipResult {
    pub index: usize,
    pub folder: String,
    pub video_url: String,
    pub idea: ClipIdea,
    #[serde(default)]
    pub youtube: UploadState,
    #[serde(default)]
    pub instagram: UploadState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct JobState {
    pub id: String,
    pub created: String,
    pub status: String, // "running", "done", "error", "interrupted"
    pub step: String,
    pub url: String,
    pub goal: String,
    pub count: usize,
    pub provider: String,
    #[serde(default)]
    pub quality: u32,
    #[serde(default)]
    pub download_mode: String,
    pub video: VideoInfo,
    pub clips: Vec<ClipResult>,
    pub logs: Vec<String>,
    pub error: Option<String>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    Youtube,
    Instagram,
}

// ---------- state helpers ----------

fn job_dir(cfg: &Config, id: &str) -> PathBuf {
    cfg.output_dir.join(id)
}

fn persist(cfg: &Config, job: &JobState) {
    let dir = job_dir(cfg, &job.id);
    if dir.exists() {
        if let Ok(s) = serde_json::to_string_pretty(job) {
            let _ = std::fs::write(dir.join("job.json"), s);
        }
    }
}

pub fn update(cfg: &Config, jobs: &Jobs, id: &str, f: impl FnOnce(&mut JobState)) {
    let mut map = jobs.lock().unwrap();
    if let Some(job) = map.get_mut(id) {
        f(job);
        persist(cfg, job);
    }
}

pub fn log(cfg: &Config, jobs: &Jobs, id: &str, msg: impl Into<String>) {
    let line = format!("[{}] {}", util::now_hms(), msg.into());
    println!("{line}");
    update(cfg, jobs, id, |j| j.logs.push(line));
}

fn step(cfg: &Config, jobs: &Jobs, id: &str, s: &str) {
    log(cfg, jobs, id, s);
    update(cfg, jobs, id, |j| j.step = s.to_string());
}

/// Load previous jobs from output/*/job.json so history survives restarts.
pub fn load_history(cfg: &Config) -> Jobs {
    let mut map = HashMap::new();
    if let Ok(rd) = std::fs::read_dir(&cfg.output_dir) {
        for e in rd.flatten() {
            let p = e.path().join("job.json");
            if let Ok(s) = std::fs::read_to_string(&p) {
                if let Ok(mut j) = serde_json::from_str::<JobState>(&s) {
                    if j.status == "running" {
                        j.status = "interrupted".into();
                    }
                    for c in j.clips.iter_mut() {
                        for u in [&mut c.youtube, &mut c.instagram] {
                            if u.status == "uploading" {
                                u.status = "error".into();
                                u.message = "interrupted — try again".into();
                            }
                        }
                    }
                    map.insert(j.id.clone(), j);
                }
            }
        }
    }
    Arc::new(Mutex::new(map))
}

/// Register a new job and return its id (the output folder name).
pub fn create_job(cfg: &Config, jobs: &Jobs, req: &JobRequest) -> Result<String> {
    if !req.url.contains("youtu") {
        bail!("Please paste a YouTube video link");
    }
    if req.goal.trim().len() < 10 {
        bail!("Please describe your channel goal (a sentence or two)");
    }
    let id = format!("{}", chrono::Local::now().format("%Y%m%d-%H%M%S"));
    std::fs::create_dir_all(job_dir(cfg, &id))?;
    let job = JobState {
        id: id.clone(),
        created: chrono::Local::now().to_rfc3339(),
        status: "running".into(),
        step: "Starting".into(),
        url: req.url.trim().to_string(),
        goal: req.goal.trim().to_string(),
        count: req.count.unwrap_or(cfg.clip_count).clamp(1, 50),
        provider: req.provider.clone().unwrap_or_else(|| cfg.ai.provider.clone()),
        quality: req.quality.unwrap_or(cfg.download.max_height).clamp(144, 4320),
        download_mode: req
            .download_mode
            .clone()
            .filter(|m| m == "full" || m == "sections")
            .unwrap_or_else(|| cfg.download.mode.clone()),
        video: VideoInfo::default(),
        clips: vec![],
        logs: vec![],
        error: None,
    };
    persist(cfg, &job);
    jobs.lock().unwrap().insert(id.clone(), job);
    Ok(id)
}

pub async fn run_job(jobs: Jobs, id: String, req: JobRequest) {
    let cfg = match config::load() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e:#}");
            return;
        }
    };
    let result = run_inner(&cfg, &jobs, &id, &req).await;
    match result {
        Ok(()) => {
            step(&cfg, &jobs, &id, "Done");
            update(&cfg, &jobs, &id, |j| j.status = "done".into());
        }
        Err(e) => {
            let msg = format!("{e:#}");
            log(&cfg, &jobs, &id, format!("ERROR: {msg}"));
            update(&cfg, &jobs, &id, |j| {
                j.status = "error".into();
                j.step = "Failed".into();
                j.error = Some(msg);
            });
        }
    }
}

async fn run_inner(cfg: &Config, jobs: &Jobs, id: &str, req: &JobRequest) -> Result<()> {
    let dir = job_dir(cfg, id);
    let (count, provider, url, goal, height, mut mode) = {
        let m = jobs.lock().unwrap();
        let j = &m[id];
        (j.count, j.provider.clone(), j.url.clone(), j.goal.clone(), j.quality, j.download_mode.clone())
    };

    // 1. video info
    step(cfg, jobs, id, "Reading video info");
    let (info, raw) = transcript::fetch_info(cfg, &url).await?;
    log(cfg, jobs, id, format!("Video: \"{}\" ({})", info.title, util::hms(info.duration)));
    update(cfg, jobs, id, |j| j.video = info.clone());

    // 2. transcript
    step(cfg, jobs, id, "Extracting transcript with timestamps");
    let (lang, auto) = transcript::choose_lang(&raw, &cfg.tools.preferred_languages)
        .context("This video has no captions/transcript on YouTube, so it can't be analysed")?;
    log(cfg, jobs, id, format!("Using {} captions: {lang}", if auto { "auto-generated" } else { "uploaded" }));
    let words = transcript::download_captions(cfg, &url, &dir, &lang, auto).await?;
    let timed = transcript::to_timed_lines(&words);
    std::fs::write(dir.join("transcript_timestamped.txt"), &timed)?;
    std::fs::write(dir.join("transcript.txt"), transcript::plain_text(&words))?;
    std::fs::write(dir.join("words.json"), serde_json::to_string(&words)?)?;
    log(cfg, jobs, id, format!("Transcript: {} words", words.len()));

    // 3. AI clip picking
    step(cfg, jobs, id, "AI is finding high-potential reels");
    let prompt = llm::build_prompt(&goal, &info, &timed, count, cfg.min_clip_seconds, cfg.max_clip_seconds);
    std::fs::write(dir.join("prompt.txt"), &prompt)?;
    let log_fn = {
        let (cfg2, jobs2, id2) = (cfg.clone(), jobs.clone(), id.to_string());
        move |m: String| log(&cfg2, &jobs2, &id2, m)
    };
    let (ideas, raw_reply, used) = llm::find_clips(cfg, &provider, &prompt, &dir, &log_fn).await?;
    std::fs::write(dir.join("ai_reply.txt"), &raw_reply)?;
    log(cfg, jobs, id, format!("{used} suggested {} candidate clips", ideas.len()));
    let duration = if info.duration > 0.0 { info.duration } else { words.last().map(|w| w.end).unwrap_or(0.0) };
    let chosen = refine(ideas, &words, duration, cfg, count);
    if chosen.is_empty() {
        bail!("The AI suggestions could not be turned into valid clips");
    }
    std::fs::write(dir.join("clips.json"), serde_json::to_string_pretty(&chosen)?)?;
    log(cfg, jobs, id, format!("Selected top {} clips", chosen.len()));

    // 4 + 5. download (whole video, or only the clip parts) and render reels
    let clips_dir = dir.join("clips");
    std::fs::create_dir_all(&clips_dir)?;
    let mut full_source: Option<PathBuf> = None;
    if mode == "full" {
        log(cfg, jobs, id, format!("Downloading full video at up to {height}p"));
        full_source = Some(download_full(cfg, jobs, id, &url, &dir, height).await?);
    } else {
        log(cfg, jobs, id, format!("Downloading only the reel parts at up to {height}p (saves data)"));
    }
    for (i, idea) in chosen.iter().enumerate() {
        let n = chosen.len();
        let folder = format!("{:02}_{}", i + 1, util::slugify(&idea.title, 40));
        let cdir = clips_dir.join(&folder);
        std::fs::create_dir_all(&cdir)?;

        let (src, seek, is_section) = if mode == "sections" {
            let s0 = (idea.start - SECTION_PAD).max(0.0);
            let s1 = (idea.end + SECTION_PAD).min(duration.max(idea.end));
            step(cfg, jobs, id, &format!("Downloading part {}/{n}: {}", i + 1, idea.title));
            let progress = progress_fn(cfg, jobs, id, format!("Downloading part {}/{n}", i + 1));
            match video::download_section(cfg, &url, &cdir, s0, s1, height, &progress).await {
                Ok(p) => (p, idea.start - s0, true),
                Err(e) => {
                    log(cfg, jobs, id, format!("Part download failed ({e:#}). Switching to full video download."));
                    mode = "full".into();
                    let p = download_full(cfg, jobs, id, &url, &dir, height).await?;
                    full_source = Some(p.clone());
                    (p, idea.start, false)
                }
            }
        } else {
            (full_source.clone().expect("full source downloaded"), idea.start, false)
        };

        step(cfg, jobs, id, &format!("Rendering reel {}/{n}: {}", i + 1, idea.title));
        if cfg.video.captions {
            video::write_ass(cfg, &words, idea.start, idea.end, &cdir.join("captions.ass"))?;
        }
        video::render(cfg, &src, seek, idea.end - idea.start, &cdir, cfg.video.captions).await?;
        if is_section && !cfg.download.keep_source {
            let _ = std::fs::remove_file(&src);
        }
        write_post_files(cfg, &info, idea, &cdir)?;
        let result = ClipResult {
            index: i,
            video_url: format!("/files/{id}/clips/{folder}/reel.mp4"),
            folder: folder.clone(),
            idea: idea.clone(),
            youtube: UploadState::default(),
            instagram: UploadState::default(),
        };
        update(cfg, jobs, id, |j| j.clips.push(result));
    }
    if let (Some(src), false) = (&full_source, cfg.download.keep_source) {
        let _ = std::fs::remove_file(src);
        log(cfg, jobs, id, "Deleted the downloaded source video (keep_source = false)");
    }

    // 6. optional auto-upload
    for (enabled, platform) in [(req.auto_youtube, Platform::Youtube), (req.auto_instagram, Platform::Instagram)] {
        if !enabled {
            continue;
        }
        step(cfg, jobs, id, &format!("Uploading to {platform:?}"));
        for i in 0..chosen.len() {
            upload_clip(jobs.clone(), id.to_string(), i, platform).await;
        }
    }
    Ok(())
}

const SECTION_PAD: f64 = 1.0;

/// Progress callback that updates the job's step text at most ~once per second.
fn progress_fn(cfg: &Config, jobs: &Jobs, id: &str, label: String) -> impl Fn(&video::Progress) + Send + Sync {
    let (cfg, jobs, id) = (cfg.clone(), jobs.clone(), id.to_string());
    let last = Mutex::new(std::time::Instant::now() - std::time::Duration::from_secs(5));
    move |p: &video::Progress| {
        let mut l = last.lock().unwrap();
        if l.elapsed() < std::time::Duration::from_millis(900) {
            return;
        }
        *l = std::time::Instant::now();
        let mut s = format!("{label}… {:.0}%", p.percent);
        if !p.total.is_empty() {
            s.push_str(&format!(" of {}", p.total));
        }
        if !p.speed.is_empty() {
            s.push_str(&format!(" · {}", p.speed));
        }
        if !p.eta.is_empty() {
            s.push_str(&format!(" · ETA {}", p.eta));
        }
        update(&cfg, &jobs, &id, |j| j.step = s);
    }
}

async fn download_full(cfg: &Config, jobs: &Jobs, id: &str, url: &str, dir: &Path, height: u32) -> Result<PathBuf> {
    step(cfg, jobs, id, "Downloading full video");
    let progress = progress_fn(cfg, jobs, id, "Downloading full video".into());
    let p = video::download(cfg, url, dir, height, &progress).await?;
    let mb = std::fs::metadata(&p).map(|m| m.len() as f64 / 1_048_576.0).unwrap_or(0.0);
    log(cfg, jobs, id, format!("Downloaded full video ({mb:.0} MB)"));
    Ok(p)
}

fn overlaps(a: &ClipIdea, b: &ClipIdea) -> bool {
    a.start < b.end && b.start < a.end
}

fn ends_sentence(w: &Word) -> bool {
    w.text.ends_with(['.', '?', '!'])
}

/// Clean up AI timestamps: snap to word boundaries, enforce length, remove overlaps, rank, take top N.
pub fn refine(mut ideas: Vec<ClipIdea>, words: &[Word], duration: f64, cfg: &Config, n: usize) -> Vec<ClipIdea> {
    let (min, max) = (cfg.min_clip_seconds, cfg.max_clip_seconds.max(cfg.min_clip_seconds + 5.0));
    for i in ideas.iter_mut() {
        let c = |x: f64| x.clamp(0.0, 100.0);
        let weighted = (0.45 * c(i.virality_score) + 0.30 * c(i.tam_score) + 0.25 * c(i.goal_fit_score)).round();
        // Use our weighted score; fall back to the AI's own overall score if sub-scores are missing.
        i.overall_score = if weighted > 0.0 { weighted } else { c(i.overall_score) };
    }
    ideas.sort_by(|a, b| b.overall_score.partial_cmp(&a.overall_score).unwrap_or(std::cmp::Ordering::Equal));

    let mut out: Vec<ClipIdea> = vec![];
    for mut c in ideas {
        c.start = c.start.clamp(0.0, duration);
        c.end = c.end.clamp(0.0, duration);
        if c.end <= c.start {
            continue;
        }
        if let Some(w) = words.iter().find(|w| w.start >= c.start - 0.75) {
            c.start = w.start;
        }
        if let Some(w) = words.iter().rev().find(|w| w.end <= c.end + 0.75 && w.end > c.start) {
            c.end = w.end;
        }
        let d = c.end - c.start;
        if d > max {
            let limit = c.start + max;
            let cut = words
                .iter()
                .rev()
                .find(|w| w.end <= limit && w.end >= c.start + min && ends_sentence(w))
                .or_else(|| words.iter().rev().find(|w| w.end <= limit));
            if let Some(w) = cut {
                c.end = w.end;
            }
        } else if d < min {
            let target = c.start + min;
            let ext = words
                .iter()
                .find(|w| w.end >= target && w.end <= c.start + max && ends_sentence(w))
                .or_else(|| words.iter().find(|w| w.end >= target));
            match ext {
                Some(w) => c.end = w.end,
                None => continue,
            }
        }
        c.start = (c.start - 0.15).max(0.0);
        c.end = (c.end + 0.3).min(duration);
        if c.end - c.start < min * 0.8 || out.iter().any(|o| overlaps(o, &c)) {
            continue;
        }
        out.push(c);
        if out.len() >= n {
            break;
        }
    }
    out
}

pub fn yt_title(cfg: &Config, idea: &ClipIdea) -> String {
    let base = if idea.youtube_title.trim().is_empty() { &idea.title } else { &idea.youtube_title };
    let mut t = util::truncate_chars(base.trim(), 100);
    if cfg.youtube.add_shorts_tag && t.chars().count() <= 92 && !t.contains("#Shorts") {
        t.push_str(" #Shorts");
    }
    t
}

pub fn yt_description(cfg: &Config, info: &VideoInfo, idea: &ClipIdea) -> String {
    let mut d = idea.youtube_description.trim().to_string();
    if !idea.hashtags.is_empty() {
        d.push_str("\n\n");
        d.push_str(&idea.hashtags.join(" "));
    }
    if cfg.youtube.credit_source && !info.url.is_empty() {
        d.push_str(&format!("\n\nSource: {} ({})", info.title, info.url));
    }
    util::truncate_chars(&d, 4900)
}

pub fn ig_caption(idea: &ClipIdea) -> String {
    let mut c = idea.caption.trim().to_string();
    if !idea.hashtags.is_empty() {
        c.push_str("\n\n");
        c.push_str(&idea.hashtags.join(" "));
    }
    util::truncate_chars(&c, 2100)
}

fn yt_tags(idea: &ClipIdea) -> Vec<String> {
    let mut total = 0;
    idea.hashtags
        .iter()
        .map(|t| t.trim_start_matches('#').to_string())
        .filter(|t| {
            total += t.len() + 1;
            total < 450
        })
        .collect()
}

fn write_post_files(cfg: &Config, info: &VideoInfo, idea: &ClipIdea, dir: &Path) -> Result<()> {
    let text = format!(
        "===== YOUTUBE SHORTS =====\nTitle:\n{}\n\nDescription:\n{}\n\n===== INSTAGRAM REELS =====\nCaption:\n{}\n\n===== ANALYSIS =====\nClip: {} → {} ({:.0}s)\nOverall score: {:.0}  |  Virality: {:.0}  |  TAM: {:.0}  |  Goal fit: {:.0}\nHook: {}\nWhy it can go viral: {}\nTarget audience: {}\n",
        yt_title(cfg, idea),
        yt_description(cfg, info, idea),
        ig_caption(idea),
        util::hms(idea.start),
        util::hms(idea.end),
        idea.end - idea.start,
        idea.overall_score,
        idea.virality_score,
        idea.tam_score,
        idea.goal_fit_score,
        idea.hook,
        idea.why_viral,
        idea.target_audience,
    );
    std::fs::write(dir.join("post.txt"), text)?;
    std::fs::write(dir.join("meta.json"), serde_json::to_string_pretty(idea)?)?;
    Ok(())
}

/// Upload one rendered clip to YouTube or Instagram, recording progress in the job state.
pub async fn upload_clip(jobs: Jobs, id: String, idx: usize, platform: Platform) {
    let cfg = match config::load() {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e:#}");
            return;
        }
    };
    let found = {
        let m = jobs.lock().unwrap();
        m.get(&id).and_then(|j| j.clips.get(idx).map(|c| (c.clone(), j.video.clone())))
    };
    let Some((clip, info)) = found else { return };
    let set = |s: &str, msg: String, link: String| {
        update(&cfg, &jobs, &id, |j| {
            if let Some(c) = j.clips.get_mut(idx) {
                let u = if platform == Platform::Youtube { &mut c.youtube } else { &mut c.instagram };
                u.status = s.into();
                u.message = msg;
                u.link = link;
            }
        })
    };
    set("uploading", "Uploading…".into(), String::new());
    log(&cfg, &jobs, &id, format!("Uploading reel {} to {platform:?}", idx + 1));
    let file = job_dir(&cfg, &id).join("clips").join(&clip.folder).join("reel.mp4");
    let log_fn = {
        let (cfg2, jobs2, id2) = (cfg.clone(), jobs.clone(), id.clone());
        move |m: String| log(&cfg2, &jobs2, &id2, m)
    };
    let res = match platform {
        Platform::Youtube => youtube::upload(
            &cfg,
            &file,
            &yt_title(&cfg, &clip.idea),
            &yt_description(&cfg, &info, &clip.idea),
            &yt_tags(&clip.idea),
        )
        .await
        .map(|vid| format!("https://youtube.com/shorts/{vid}")),
        Platform::Instagram => instagram::publish_reel(&cfg, &file, &ig_caption(&clip.idea), &log_fn).await,
    };
    match res {
        Ok(link) => {
            log(&cfg, &jobs, &id, format!("Reel {} posted to {platform:?}: {link}", idx + 1));
            set("done", "Posted".into(), link);
        }
        Err(e) => {
            let msg = format!("{e:#}");
            log(&cfg, &jobs, &id, format!("Upload of reel {} to {platform:?} failed: {msg}", idx + 1));
            set("error", msg, String::new());
        }
    }
}
