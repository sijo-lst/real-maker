//! The "brain": asks Claude (via the Claude Code CLI) or a local Ollama model to pick viral clips.

use crate::{config::Config, transcript::VideoInfo, util};
use anyhow::{anyhow, bail, Context, Result};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::path::Path;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::AsyncWriteExt;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ClipIdea {
    pub title: String,
    #[serde(deserialize_with = "de_num", alias = "start_seconds", alias = "start_time")]
    pub start: f64,
    #[serde(deserialize_with = "de_num", alias = "end_seconds", alias = "end_time")]
    pub end: f64,
    pub hook: String,
    pub why_viral: String,
    pub target_audience: String,
    #[serde(deserialize_with = "de_num")]
    pub virality_score: f64,
    #[serde(deserialize_with = "de_num")]
    pub tam_score: f64,
    #[serde(deserialize_with = "de_num")]
    pub goal_fit_score: f64,
    #[serde(deserialize_with = "de_num")]
    pub overall_score: f64,
    pub youtube_title: String,
    pub youtube_description: String,
    pub caption: String,
    #[serde(deserialize_with = "de_tags")]
    pub hashtags: Vec<String>,
}

fn parse_time_str(s: &str) -> f64 {
    let s = s.trim().trim_end_matches('s').trim();
    if s.contains(':') {
        s.split(':')
            .fold(0.0, |acc, p| acc * 60.0 + p.trim().parse::<f64>().unwrap_or(0.0))
    } else {
        s.parse().unwrap_or(0.0)
    }
}

fn de_num<'de, D: Deserializer<'de>>(d: D) -> Result<f64, D::Error> {
    Ok(match Value::deserialize(d)? {
        Value::Number(n) => n.as_f64().unwrap_or(0.0),
        Value::String(s) => parse_time_str(&s),
        _ => 0.0,
    })
}

fn de_tags<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<String>, D::Error> {
    let raw: Vec<String> = match Value::deserialize(d)? {
        Value::Array(a) => a.into_iter().filter_map(|v| v.as_str().map(String::from)).collect(),
        Value::String(s) => s
            .split(|c: char| c.is_whitespace() || c == ',')
            .map(String::from)
            .collect(),
        _ => vec![],
    };
    Ok(raw
        .into_iter()
        .map(|t| t.trim().trim_start_matches('#').replace(' ', ""))
        .filter(|t| !t.is_empty())
        .map(|t| format!("#{t}"))
        .collect())
}

pub fn build_prompt(
    goal: &str,
    info: &VideoInfo,
    timed_transcript: &str,
    n: usize,
    min: f64,
    max: f64,
) -> String {
    let candidates = n + (n / 2).max(3);
    format!(
        r##"You are an elite short-form video strategist who has grown multiple YouTube Shorts and Instagram Reels channels to millions of followers. You know exactly which moments of a long video go viral as a standalone vertical clip.

CHANNEL GOAL (the channel these reels will be posted on — its niche, audience and purpose):
"""
{goal}
"""

SOURCE VIDEO: "{title}" by {channel} (length {len})

TASK: Find the {candidates} best moments in the transcript below to cut into standalone vertical reels of {min:.0}-{max:.0} seconds each, then score each one.

Scoring (0-100 each):
- virality_score: strength of the hook in the first 3 seconds, curiosity gap, emotion (surprise, humor, outrage, inspiration, awe), bold or contrarian claim, quotability, satisfying payoff/punchline, re-watch and share potential.
- tam_score: Total Addressable Market — how many people on Shorts/Reels would care about this topic. Universal topics (money, health, relationships, career, psychology, success, fear, status) score high; insider jargon and narrow niches score low.
- goal_fit_score: how well the clip serves the CHANNEL GOAL and attracts the channel's ideal viewer.

Hard rules:
1. Each clip MUST make complete sense on its own with zero prior context. Start on a strong hook sentence — never mid-sentence, never on filler ("so", "and", "um", "yeah"). End on a complete thought or punchline, not mid-sentence.
2. "start" and "end" are numbers in SECONDS copied from the [start → end] markers in the transcript: start = the start of the first line of the clip, end = the end of its last line.
3. end - start must be between {min:.0} and {max:.0} seconds.
4. Clips must not overlap each other.
5. Write title, hook, captions and hashtags in the main language of the transcript.
6. youtube_title: max 80 characters, curiosity-driven, honest (no fake clickbait).
7. youtube_description: 1-3 sentences that add context and make people want to watch.
8. caption: Instagram caption, 1-3 short punchy lines plus a call to action (comment/follow/save).
9. hashtags: 5-10 relevant hashtags, mixing broad and niche.
10. overall_score: your overall judgement of reach potential for THIS channel.

Return ONLY valid JSON (no markdown fences, no commentary) in exactly this shape, best clip first:
{{"clips":[{{"title":"short internal name","start":123.4,"end":168.9,"hook":"the first sentence viewers hear","why_viral":"one or two sentences","target_audience":"who will share this","virality_score":0,"tam_score":0,"goal_fit_score":0,"overall_score":0,"youtube_title":"","youtube_description":"","caption":"","hashtags":["#example"]}}]}}

TRANSCRIPT (each line: [start → end] text, times in seconds):
{timed_transcript}"##,
        goal = goal.trim(),
        title = info.title,
        channel = info.channel,
        len = util::hms(info.duration),
    )
}

async fn ask_claude(cfg: &Config, prompt: &str, workdir: &Path) -> Result<String> {
    let mut c = util::command(&cfg.ai.claude_command);
    c.arg("-p").arg("--output-format").arg("json");
    if !cfg.ai.claude_model.trim().is_empty() {
        c.arg("--model").arg(cfg.ai.claude_model.trim());
    }
    c.stdin(Stdio::piped())
        .current_dir(workdir)
        .env_remove("CLAUDECODE"); // allow running even when launched from inside Claude Code
    let mut child = c
        .spawn()
        .context("Could not start the 'claude' command. Is Claude Code installed and logged in?")?;
    let mut stdin = child.stdin.take().ok_or_else(|| anyhow!("no stdin"))?;
    stdin.write_all(prompt.as_bytes()).await?;
    drop(stdin);
    let out = tokio::time::timeout(
        Duration::from_secs(cfg.ai.timeout_secs),
        child.wait_with_output(),
    )
    .await
    .map_err(|_| anyhow!("Claude took longer than {}s", cfg.ai.timeout_secs))??;
    let stdout = String::from_utf8_lossy(&out.stdout);
    if !out.status.success() {
        bail!(
            "Claude failed: {} {}",
            util::tail(&String::from_utf8_lossy(&out.stderr), 800),
            util::tail(&stdout, 800)
        );
    }
    let v: Value = serde_json::from_str(stdout.trim())
        .with_context(|| format!("unexpected Claude output: {}", util::tail(&stdout, 500)))?;
    if v["is_error"].as_bool() == Some(true) {
        bail!("Claude error: {}", v["result"].as_str().unwrap_or("unknown"));
    }
    Ok(v["result"].as_str().unwrap_or_default().to_string())
}

async fn ask_ollama(cfg: &Config, prompt: &str) -> Result<String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(cfg.ai.timeout_secs))
        .build()?;
    let url = format!("{}/api/generate", cfg.ai.ollama_url.trim_end_matches('/'));
    let body = serde_json::json!({
        "model": cfg.ai.ollama_model,
        "prompt": prompt,
        "stream": false,
        "format": "json",
        "options": { "num_ctx": cfg.ai.ollama_num_ctx, "temperature": 0.4 }
    });
    let resp = client
        .post(&url)
        .json(&body)
        .send()
        .await
        .context("Could not reach Ollama. Is the Ollama app running?")?;
    let status = resp.status();
    let v: Value = resp.json().await?;
    if !status.is_success() {
        bail!("Ollama error: {}", v["error"].as_str().unwrap_or("unknown"));
    }
    Ok(v["response"].as_str().unwrap_or_default().to_string())
}

pub fn parse_clips(text: &str) -> Result<Vec<ClipIdea>> {
    let t = text.trim();
    let s = t.find(['{', '[']).ok_or_else(|| anyhow!("AI reply contained no JSON"))?;
    let e = t.rfind(['}', ']']).ok_or_else(|| anyhow!("AI reply contained no JSON"))?;
    if e <= s {
        bail!("AI reply contained no JSON");
    }
    let v: Value = serde_json::from_str(&t[s..=e]).context("AI reply was not valid JSON")?;
    let arr = if v.is_array() { v } else { v["clips"].clone() };
    let clips: Vec<ClipIdea> =
        serde_json::from_value(arr).context("AI reply had an unexpected JSON shape")?;
    if clips.is_empty() {
        bail!("AI returned zero clips");
    }
    Ok(clips)
}

/// Ask the chosen provider; "auto" tries Claude first and falls back to Ollama.
/// Returns (ideas, raw reply, provider actually used).
pub async fn find_clips(
    cfg: &Config,
    provider: &str,
    prompt: &str,
    workdir: &Path,
    log: &(dyn Fn(String) + Send + Sync),
) -> Result<(Vec<ClipIdea>, String, String)> {
    let order: Vec<&str> = match provider {
        "ollama" => vec!["ollama"],
        "auto" => vec!["claude", "ollama"],
        _ => vec!["claude"],
    };
    let mut last_err = anyhow!("no AI provider configured");
    for p in order {
        log(format!("Asking {p} to find the best clips (this can take a few minutes)…"));
        let reply = match p {
            "ollama" => ask_ollama(cfg, prompt).await,
            _ => ask_claude(cfg, prompt, workdir).await,
        };
        match reply.and_then(|r| parse_clips(&r).map(|c| (c, r))) {
            Ok((clips, raw)) => return Ok((clips, raw, p.to_string())),
            Err(e) => {
                log(format!("{p} failed: {e:#}"));
                last_err = e;
            }
        }
    }
    Err(last_err)
}
