//! Fetching video info + captions via yt-dlp and turning them into word-level timestamps.

use crate::{config::Config, util};
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct VideoInfo {
    pub id: String,
    pub title: String,
    pub channel: String,
    pub duration: f64,
    pub url: String,
    pub language: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Word {
    pub start: f64,
    pub end: f64,
    pub text: String,
}

pub fn ytdlp(cfg: &Config) -> tokio::process::Command {
    let mut c = util::command(&cfg.tools.yt_dlp);
    // Make yt-dlp print UTF-8 (Windows consoles otherwise mangle non-English titles/filenames).
    c.env("PYTHONIOENCODING", "utf-8").env("PYTHONUTF8", "1");
    c.arg("--no-playlist").arg("--no-warnings");
    c.args(&cfg.tools.yt_dlp_extra_args);
    c
}

pub async fn fetch_info(cfg: &Config, url: &str) -> Result<(VideoInfo, Value)> {
    let mut c = ytdlp(cfg);
    c.arg("-J").arg(url);
    let out = util::run(c, "yt-dlp").await?;
    let v: Value = serde_json::from_str(&out).context("yt-dlp returned unreadable video info")?;
    let info = VideoInfo {
        id: v["id"].as_str().unwrap_or("video").to_string(),
        title: v["title"].as_str().unwrap_or("").to_string(),
        channel: v["channel"]
            .as_str()
            .or(v["uploader"].as_str())
            .unwrap_or("")
            .to_string(),
        duration: v["duration"].as_f64().unwrap_or(0.0),
        url: v["webpage_url"].as_str().unwrap_or(url).to_string(),
        language: v["language"].as_str().map(String::from),
    };
    Ok((info, v))
}

fn keys(v: &Value) -> Vec<String> {
    v.as_object()
        .map(|m| m.keys().filter(|k| *k != "live_chat").cloned().collect())
        .unwrap_or_default()
}

/// Pick the best caption track. Returns (language key, is_auto_generated).
pub fn choose_lang(v: &Value, preferred: &[String]) -> Option<(String, bool)> {
    let manual = keys(&v["subtitles"]);
    let auto = keys(&v["automatic_captions"]);
    let lang = v["language"].as_str();
    let matches = |k: &str, p: &str| k == p || k.starts_with(&format!("{p}-"));

    for p in preferred {
        if let Some(k) = manual.iter().find(|k| matches(k, p)) {
            return Some((k.clone(), false));
        }
    }
    if let Some(l) = lang {
        if let Some(k) = manual.iter().find(|k| matches(k, l)) {
            return Some((k.clone(), false));
        }
    }
    // Original-language auto captions are far better than machine translations.
    // Videos with dubbed audio tracks list many "<lang>-orig" tracks, so match the
    // video's own language (e.g. "en-US" -> "en-orig") before the user's preferences.
    let base = |l: &str| l.split(['-', '_']).next().unwrap_or(l).to_lowercase();
    let mut orig_wanted: Vec<String> = lang.map(base).into_iter().collect();
    orig_wanted.extend(preferred.iter().map(|p| base(p)));
    for w in &orig_wanted {
        if let Some(k) = auto.iter().find(|k| k.as_str() == format!("{w}-orig")) {
            return Some((k.clone(), true));
        }
    }
    if lang.is_none() {
        if let Some(k) = auto.iter().find(|k| k.ends_with("-orig")) {
            return Some((k.clone(), true));
        }
    }
    if let Some(l) = lang {
        if let Some(k) = auto.iter().find(|k| k.as_str() == l) {
            return Some((k.clone(), true));
        }
    }
    for p in preferred {
        if let Some(k) = auto.iter().find(|k| k.as_str() == p) {
            return Some((k.clone(), true));
        }
    }
    if let Some(k) = manual.first() {
        return Some((k.clone(), false));
    }
    None
}

pub async fn download_captions(
    cfg: &Config,
    url: &str,
    dir: &Path,
    lang: &str,
    auto: bool,
) -> Result<Vec<Word>> {
    let mut c = ytdlp(cfg);
    c.arg("--skip-download")
        .arg(if auto { "--write-auto-subs" } else { "--write-subs" })
        .arg("--sub-langs")
        .arg(lang)
        .arg("--sub-format")
        .arg("json3/vtt/best")
        .arg("-o")
        .arg(dir.join("captions.%(ext)s"))
        .arg(url);
    util::run(c, "yt-dlp (captions)").await?;

    let mut found = None;
    for e in std::fs::read_dir(dir)? {
        let p = e?.path();
        let name = p.file_name().unwrap_or_default().to_string_lossy().to_string();
        if name.starts_with("captions.") && (name.ends_with(".json3") || name.ends_with(".vtt")) {
            found = Some(p);
        }
    }
    let p = found.ok_or_else(|| anyhow!("yt-dlp did not save a caption file"))?;
    let s = std::fs::read_to_string(&p)?;
    let words = if p.extension().map(|e| e == "json3").unwrap_or(false) {
        parse_json3(&s)?
    } else {
        parse_vtt(&s)
    };
    if words.is_empty() {
        bail!("The caption track was empty");
    }
    Ok(words)
}

fn decode_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", " ")
}

/// Split `text` into words spread evenly between start and end.
fn push_split(words: &mut Vec<Word>, start: f64, end: f64, text: &str) {
    let parts: Vec<&str> = text.split_whitespace().collect();
    if parts.is_empty() {
        return;
    }
    let n = parts.len() as f64;
    let step = (end - start).max(0.05 * n) / n;
    for (i, p) in parts.iter().enumerate() {
        words.push(Word {
            start: start + step * i as f64,
            end: start + step * (i + 1) as f64,
            text: decode_entities(p),
        });
    }
}

fn finalize(words: &mut Vec<Word>) {
    words.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap_or(std::cmp::Ordering::Equal));
    for i in 0..words.len() {
        let next = words.get(i + 1).map(|w| w.start);
        let w = &mut words[i];
        if let Some(n) = next {
            if w.end > n {
                w.end = n.max(w.start + 0.05);
            }
        }
        if w.end - w.start > 1.5 {
            w.end = w.start + 1.5;
        }
    }
}

pub fn parse_json3(s: &str) -> Result<Vec<Word>> {
    let v: Value = serde_json::from_str(s).context("bad json3 captions")?;
    let mut words = Vec::new();
    for ev in v["events"].as_array().into_iter().flatten() {
        let Some(segs) = ev["segs"].as_array() else { continue };
        let t0 = ev["tStartMs"].as_f64().unwrap_or(0.0) / 1000.0;
        let t_end = t0 + ev["dDurationMs"].as_f64().unwrap_or(0.0) / 1000.0;
        let units: Vec<(f64, String)> = segs
            .iter()
            .filter_map(|sg| {
                let t = sg["utf8"].as_str()?;
                if t.trim().is_empty() {
                    return None;
                }
                let off = sg["tOffsetMs"].as_f64().unwrap_or(0.0) / 1000.0;
                Some((t0 + off, t.replace('\n', " ")))
            })
            .collect();
        for (i, (st, text)) in units.iter().enumerate() {
            let en = units
                .get(i + 1)
                .map(|u| u.0)
                .unwrap_or_else(|| t_end.max(*st + 0.3));
            push_split(&mut words, *st, en, text);
        }
    }
    finalize(&mut words);
    Ok(words)
}

fn parse_ts(s: &str) -> Option<f64> {
    let s = s.trim().replace(',', ".");
    let parts: Vec<&str> = s.split(':').collect();
    let mut total = 0.0;
    for p in &parts {
        total = total * 60.0 + p.parse::<f64>().ok()?;
    }
    if parts.len() < 2 {
        return None;
    }
    Some(total)
}

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for ch in s.chars() {
        match ch {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => out.push(ch),
            _ => {}
        }
    }
    out
}

pub fn parse_vtt(s: &str) -> Vec<Word> {
    let auto_style = s.contains("</c>");
    let lines: Vec<&str> = s.lines().collect();
    let mut words = Vec::new();
    let mut last_text = String::new();
    let mut i = 0;
    while i < lines.len() {
        let l = lines[i];
        i += 1;
        let Some((a_str, rest)) = l.split_once("-->") else { continue };
        let b_str = rest.split_whitespace().next().unwrap_or("");
        let (Some(a), Some(b)) = (parse_ts(a_str), parse_ts(b_str)) else { continue };
        let mut text_lines = vec![];
        while i < lines.len() && !lines[i].trim().is_empty() {
            text_lines.push(lines[i]);
            i += 1;
        }
        if auto_style {
            for t in text_lines.iter().filter(|t| t.contains('<')) {
                let mut cur = a;
                let mut buf = String::new();
                let mut rest: &str = t;
                while let Some(p) = rest.find('<') {
                    buf.push_str(&rest[..p]);
                    let after = &rest[p + 1..];
                    let Some(q) = after.find('>') else { break };
                    let tag = &after[..q];
                    rest = &after[q + 1..];
                    if let Some(ts) = parse_ts(tag) {
                        push_split(&mut words, cur, ts, &buf);
                        buf.clear();
                        cur = ts;
                    }
                }
                buf.push_str(rest);
                push_split(&mut words, cur, b, &buf);
            }
        } else {
            let text = strip_tags(&text_lines.join(" ")).trim().to_string();
            if text.is_empty() || text == last_text {
                continue;
            }
            push_split(&mut words, a, b, &text);
            last_text = text;
        }
    }
    finalize(&mut words);
    words
}

/// Group words into short timestamped lines for the AI: "[12.3 → 18.9] text".
pub fn to_timed_lines(words: &[Word]) -> String {
    let mut out = String::new();
    let mut line: Vec<&Word> = vec![];
    let flush = |line: &mut Vec<&Word>, out: &mut String| {
        if let (Some(f), Some(l)) = (line.first(), line.last()) {
            let text: Vec<&str> = line.iter().map(|w| w.text.as_str()).collect();
            out.push_str(&format!("[{:.1} → {:.1}] {}\n", f.start, l.end, text.join(" ")));
        }
        line.clear();
    };
    for w in words {
        if let (Some(first), Some(last)) = (line.first(), line.last()) {
            let gap = w.start - last.end;
            let dur = last.end - first.start;
            let sentence_end = last.text.ends_with(['.', '?', '!']);
            if gap > 1.2 || dur > 12.0 || (sentence_end && dur > 5.0) {
                flush(&mut line, &mut out);
            }
        }
        line.push(w);
    }
    flush(&mut line, &mut out);
    out
}

pub fn plain_text(words: &[Word]) -> String {
    words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")
}
