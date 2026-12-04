//! Downloading the source video and rendering vertical captioned reels with ffmpeg.

use crate::{config::Config, transcript, transcript::Word, util};
use anyhow::{anyhow, Result};
use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};

// ---------------- formats ----------------

#[derive(Debug, Clone, Serialize)]
pub struct FormatOption {
    /// "v1080" (video up to 1080p), "a-m4a", "a-mp3"
    pub id: String,
    pub kind: String,
    pub label: String,
    pub height: u32,
    pub fps: f64,
    pub ext: String,
    /// estimated size in bytes of the whole video at this quality
    pub size: Option<f64>,
}

fn fmt_size(v: &Value, duration: f64) -> Option<f64> {
    v["filesize"]
        .as_f64()
        .or(v["filesize_approx"].as_f64())
        .or_else(|| v["tbr"].as_f64().filter(|_| duration > 0.0).map(|tbr| tbr * 125.0 * duration))
}

/// Turn yt-dlp's raw format list into a short, human-friendly menu.
pub fn list_formats(raw: &Value) -> Vec<FormatOption> {
    let duration = raw["duration"].as_f64().unwrap_or(0.0);
    let formats: Vec<&Value> = raw["formats"].as_array().map(|a| a.iter().collect()).unwrap_or_default();
    let is_none = |v: &Value| v.as_str().map(|s| s == "none").unwrap_or(true);

    // best audio-only stream (prefer m4a)
    let audio = formats
        .iter()
        .filter(|f| is_none(&f["vcodec"]) && !is_none(&f["acodec"]))
        .max_by(|a, b| {
            let score = |f: &Value| {
                (if f["ext"] == "m4a" { 1_000_000.0 } else { 0.0 }) + f["abr"].as_f64().unwrap_or(0.0)
            };
            score(a).partial_cmp(&score(b)).unwrap_or(std::cmp::Ordering::Equal)
        });
    let audio_size = audio.and_then(|a| fmt_size(a, duration)).unwrap_or(0.0);

    let mut by_height: std::collections::BTreeMap<u32, &Value> = Default::default();
    for f in formats.iter().filter(|f| !is_none(&f["vcodec"])) {
        let h = f["height"].as_u64().unwrap_or(0) as u32;
        if h < 144 {
            continue;
        }
        let better = match by_height.get(&h) {
            None => true,
            Some(cur) => {
                // Prefer plain https files (not HLS playlists) with a known size, in mp4 —
                // the same kind yt-dlp's selector will actually download.
                let s = |f: &Value| {
                    let hls = f["protocol"].as_str().map(|p| p.contains("m3u8")).unwrap_or(false);
                    (if hls { 0.0 } else { 100_000.0 })
                        + (if f["ext"] == "mp4" { 10_000.0 } else { 0.0 })
                        + (if f["filesize"].is_number() { 5_000.0 } else { 0.0 })
                        + f["tbr"].as_f64().unwrap_or(0.0)
                };
                s(f) > s(cur)
            }
        };
        if better {
            by_height.insert(h, f);
        }
    }

    let mut out: Vec<FormatOption> = by_height
        .iter()
        .rev()
        .map(|(h, f)| {
            let fps = f["fps"].as_f64().unwrap_or(0.0);
            let has_audio = !is_none(&f["acodec"]);
            let size = fmt_size(f, duration).map(|s| s + if has_audio { 0.0 } else { audio_size });
            let name = match h {
                2160 => "4K".to_string(),
                1440 => "2K".to_string(),
                _ => String::new(),
            };
            FormatOption {
                id: format!("v{h}"),
                kind: "video".into(),
                label: format!(
                    "{h}p{}{}",
                    if fps > 30.5 { format!("{}", fps.round()) } else { String::new() },
                    if name.is_empty() { String::new() } else { format!(" ({name})") }
                ),
                height: *h,
                fps,
                ext: "mp4".into(),
                size,
            }
        })
        .collect();
    if audio.is_some() {
        out.push(FormatOption { id: "a-m4a".into(), kind: "audio".into(), label: "Audio only (M4A)".into(), height: 0, fps: 0.0, ext: "m4a".into(), size: Some(audio_size).filter(|s| *s > 0.0) });
        out.push(FormatOption { id: "a-mp3".into(), kind: "audio".into(), label: "Audio only (MP3)".into(), height: 0, fps: 0.0, ext: "mp3".into(), size: Some(audio_size).filter(|s| *s > 0.0) });
    }
    out
}

pub fn video_selector(h: u32) -> String {
    format!("bv*[height<={h}][ext=mp4]+ba[ext=m4a]/bv*[height<={h}]+ba/b[height<={h}]/b")
}

// ---------------- downloading ----------------

#[derive(Debug, Clone, Default, Serialize)]
pub struct Progress {
    pub percent: f64,
    pub speed: String,
    pub eta: String,
    pub total: String,
}

const PROGRESS_TEMPLATE: &str =
    "download:[PROG]%(progress._percent_str)s|%(progress._speed_str)s|%(progress._eta_str)s|%(progress._total_bytes_str)s|%(progress._total_bytes_estimate_str)s";

pub fn parse_progress(line: &str) -> Option<Progress> {
    let rest = line.strip_prefix("[PROG]")?;
    let rest = util::strip_ansi(rest);
    let p: Vec<&str> = rest.split('|').map(|s| s.trim()).collect();
    let clean = |s: Option<&&str>| s.map(|x| x.to_string()).filter(|x| !x.is_empty() && x != "N/A" && x != "Unknown").unwrap_or_default();
    let total = clean(p.get(3));
    Some(Progress {
        percent: p.first().and_then(|s| s.trim_end_matches('%').trim().parse().ok()).unwrap_or(0.0),
        speed: clean(p.get(1)),
        eta: clean(p.get(2)),
        total: if total.is_empty() { clean(p.get(4)) } else { total },
    })
}

/// yt-dlp command with the user's bandwidth settings and machine-readable progress.
pub fn download_cmd(cfg: &Config) -> tokio::process::Command {
    let d = &cfg.download;
    let mut c = transcript::ytdlp(cfg);
    if !d.rate_limit.trim().is_empty() {
        c.arg("--limit-rate").arg(d.rate_limit.trim());
    }
    if d.concurrent_fragments > 1 {
        c.arg("--concurrent-fragments").arg(d.concurrent_fragments.min(16).to_string());
    }
    c.arg("--retries").arg(d.retries.to_string());
    c.arg("--newline").arg("--progress").arg("--progress-template").arg(PROGRESS_TEMPLATE);
    // Only point yt-dlp at ffmpeg when the user configured a custom path.
    if cfg.tools.ffmpeg != "ffmpeg" {
        c.arg("--ffmpeg-location").arg(&cfg.tools.ffmpeg);
    }
    c
}

/// Download the whole video (once; reused if already present).
pub async fn download(cfg: &Config, url: &str, dir: &Path, height: u32, on_progress: &(dyn Fn(&Progress) + Send + Sync)) -> Result<PathBuf> {
    if let Some(p) = find_file(dir, "source.") {
        return Ok(p);
    }
    let mut c = download_cmd(cfg);
    c.arg("-f").arg(video_selector(height)).arg("--merge-output-format").arg("mp4");
    c.arg("-o").arg(dir.join("source.%(ext)s")).arg(url);
    util::run_streaming(c, "yt-dlp (video download)", |l| {
        if let Some(p) = parse_progress(l) {
            on_progress(&p)
        }
    })
    .await?;
    find_file(dir, "source.").ok_or_else(|| anyhow!("video download finished but no file was found"))
}

/// Download only [start, end] of the video — uses a fraction of the bandwidth of a full download.
pub async fn download_section(cfg: &Config, url: &str, dir: &Path, start: f64, end: f64, height: u32, on_progress: &(dyn Fn(&Progress) + Send + Sync)) -> Result<PathBuf> {
    if let Some(p) = find_file(dir, "section.") {
        return Ok(p);
    }
    let mut c = download_cmd(cfg);
    c.arg("-f")
        .arg(video_selector(height))
        .arg("--merge-output-format")
        .arg("mp4")
        .arg("--download-sections")
        .arg(format!("*{start:.2}-{end:.2}"))
        .arg("--force-keyframes-at-cuts")
        .arg("-o")
        .arg(dir.join("section.%(ext)s"))
        .arg(url);
    util::run_streaming(c, "yt-dlp (clip download)", |l| {
        if let Some(p) = parse_progress(l) {
            on_progress(&p)
        }
    })
    .await?;
    find_file(dir, "section.").ok_or_else(|| anyhow!("clip download finished but no file was found"))
}

pub fn find_file(dir: &Path, prefix: &str) -> Option<PathBuf> {
    std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| {
        let name = p.file_name().unwrap_or_default().to_string_lossy();
        name.starts_with(prefix)
            && !name.ends_with(".part")
            && !name.ends_with(".ytdl")
            && p.extension().map(|e| e == "mp4" || e == "mkv" || e == "webm").unwrap_or(false)
    })
}

fn ass_time(t: f64) -> String {
    let cs = (t.max(0.0) * 100.0).round() as u64;
    format!("{}:{:02}:{:02}.{:02}", cs / 360000, (cs / 6000) % 60, (cs / 100) % 60, cs % 100)
}

fn ass_clean(s: &str) -> String {
    s.replace(['{', '}', '\\'], "")
}

/// Word-by-word "karaoke" captions: 2-4 words on screen, the spoken word highlighted yellow.
pub fn write_ass(cfg: &Config, words: &[Word], clip_start: f64, clip_end: f64, path: &Path) -> Result<()> {
    let v = &cfg.video;
    let dur = clip_end - clip_start;
    let rel: Vec<Word> = words
        .iter()
        .filter(|w| w.end > clip_start && w.start < clip_end)
        .filter(|w| !(w.text.starts_with('[') && w.text.ends_with(']')))
        .map(|w| Word {
            start: (w.start - clip_start).clamp(0.0, dur),
            end: (w.end - clip_start).clamp(0.0, dur),
            text: {
                let t = ass_clean(&w.text);
                if v.caption_uppercase { t.to_uppercase() } else { t }
            },
        })
        .filter(|w| !w.text.trim().is_empty())
        .collect();

    // group into chunks
    let per = v.caption_words_per_line.max(1);
    let mut chunks: Vec<Vec<Word>> = vec![];
    for w in rel {
        let new_chunk = match chunks.last() {
            None => true,
            Some(c) => {
                let last = c.last().unwrap();
                c.len() >= per
                    || w.start - last.end > 0.6
                    || last.text.ends_with(['.', '?', '!', ','])
            }
        };
        if new_chunk {
            chunks.push(vec![w]);
        } else {
            chunks.last_mut().unwrap().push(w);
        }
    }

    let margin_v = 560;
    let mut out = format!(
        "[Script Info]\nScriptType: v4.00+\nPlayResX: 1080\nPlayResY: 1920\nWrapStyle: 0\nScaledBorderAndShadow: yes\n\n\
[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\n\
Style: Default,{font},{size},&H00FFFFFF,&H000000FF,&H00000000,&H80000000,-1,0,0,0,100,100,0,0,1,7,3,2,60,60,{margin_v},1\n\n\
[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n",
        font = v.caption_font,
        size = v.caption_font_size,
    );
    for (ci, chunk) in chunks.iter().enumerate() {
        let next_chunk_start = chunks.get(ci + 1).map(|c| c[0].start).unwrap_or(dur);
        for (wi, w) in chunk.iter().enumerate() {
            let start = w.start;
            let end = match chunk.get(wi + 1) {
                Some(n) => n.start,
                None => (w.end + 0.35).min(next_chunk_start).max(w.end),
            };
            if end <= start {
                continue;
            }
            let text: Vec<String> = chunk
                .iter()
                .enumerate()
                .map(|(k, x)| {
                    if k == wi {
                        format!("{{\\c&H00FFFF&}}{}{{\\c&HFFFFFF&}}", x.text)
                    } else {
                        x.text.clone()
                    }
                })
                .collect();
            out.push_str(&format!(
                "Dialogue: 0,{},{},Default,,0,0,0,,{}\n",
                ass_time(start),
                ass_time(end),
                text.join(" ")
            ));
        }
    }
    std::fs::write(path, out)?;
    Ok(())
}

/// Cut `duration` seconds starting at `seek` (position inside `source`), make it 1080x1920,
/// burn captions, write clip_dir/reel.mp4.
pub async fn render(cfg: &Config, source: &Path, seek: f64, duration: f64, clip_dir: &Path, with_captions: bool) -> Result<PathBuf> {
    let (start, end) = (seek, seek + duration);
    let source = std::fs::canonicalize(source)?;
    let mut vf = if cfg.video.layout == "blur" {
        "split[a][b];[a]scale=1080:1920:force_original_aspect_ratio=increase,crop=1080:1920,boxblur=20:5[bg];[b]scale=1080:1920:force_original_aspect_ratio=decrease[fg];[bg][fg]overlay=(W-w)/2:(H-h)/2".to_string()
    } else {
        "crop='min(iw,ih*9/16)':'min(ih,iw*16/9)',scale=1080:1920".to_string()
    };
    if with_captions {
        vf.push_str(",ass=captions.ass");
    }
    vf.push_str(",setsar=1");

    let mut c = util::command(&cfg.tools.ffmpeg);
    c.current_dir(clip_dir)
        .arg("-y")
        .arg("-hide_banner")
        .arg("-loglevel")
        .arg("error")
        .arg("-ss")
        .arg(format!("{start:.3}"))
        .arg("-i")
        .arg(&source)
        .arg("-t")
        .arg(format!("{:.3}", end - start))
        .arg("-vf")
        .arg(&vf)
        .arg("-c:v")
        .arg("libx264")
        .arg("-preset")
        .arg("veryfast")
        .arg("-crf")
        .arg(cfg.video.crf.to_string())
        .arg("-pix_fmt")
        .arg("yuv420p")
        .arg("-c:a")
        .arg("aac")
        .arg("-b:a")
        .arg("160k")
        .arg("-ar")
        .arg("48000")
        .arg("-movflags")
        .arg("+faststart")
        .arg("reel.mp4");
    util::run(c, "ffmpeg").await?;
    Ok(clip_dir.join("reel.mp4"))
}
