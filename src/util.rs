use anyhow::{bail, Context, Result};
use std::process::Stdio;
use tokio::process::Command;

/// Build a child-process command that never pops up a console window on Windows.
pub fn command(program: &str) -> Command {
    let mut c = Command::new(program);
    c.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    #[cfg(windows)]
    {
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    c
}

/// Run a command to completion; return stdout or a friendly error with the tail of stderr.
pub async fn run(mut cmd: Command, what: &str) -> Result<String> {
    let out = cmd.output().await.with_context(|| {
        format!("Could not start {what}. Is it installed and on PATH (or set in config.toml)?")
    })?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        bail!("{what} failed: {}{}", tail(&err, 1500), hint(&err));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Run a command, calling `on_line` for every stdout line as it arrives (for live progress).
pub async fn run_streaming(mut cmd: Command, what: &str, mut on_line: impl FnMut(&str) + Send) -> Result<String> {
    use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
    let mut child = cmd.spawn().with_context(|| {
        format!("Could not start {what}. Is it installed and on PATH (or set in config.toml)?")
    })?;
    let stdout = child.stdout.take().context("no stdout")?;
    let mut stderr = child.stderr.take().context("no stderr")?;
    let err_task = tokio::spawn(async move {
        let mut buf = Vec::new();
        let _ = stderr.read_to_end(&mut buf).await;
        String::from_utf8_lossy(&buf).into_owned()
    });
    let mut reader = BufReader::new(stdout);
    let mut out = String::new();
    let mut buf = Vec::new();
    loop {
        buf.clear();
        if reader.read_until(b'\n', &mut buf).await? == 0 {
            break;
        }
        let line = String::from_utf8_lossy(&buf);
        let line = line.trim_end_matches(['\r', '\n']);
        on_line(line);
        out.push_str(line);
        out.push('\n');
    }
    let status = child.wait().await?;
    let err = err_task.await.unwrap_or_default();
    if !status.success() {
        bail!("{what} failed: {}{}", tail(&err, 1500), hint(&err));
    }
    Ok(out)
}

/// Add a plain-language fix to well-known yt-dlp failures.
fn hint(stderr: &str) -> &'static str {
    if stderr.contains("confirm you") && stderr.contains("not a bot") {
        "\n\nFIX: YouTube is temporarily blocking anonymous downloads from your IP. Wait a while and retry, \
         or in config.toml set  yt_dlp_extra_args = [\"--cookies-from-browser\", \"firefox\"]  \
         (use a browser where you are signed in to YouTube; Chrome/Edge must be fully closed). \
         Also run  yt-dlp -U  to update."
    } else if stderr.contains("HTTP Error 403") || stderr.contains("Requested format is not available") {
        "\n\nFIX: run  yt-dlp -U  to update yt-dlp (YouTube changes often), then retry."
    } else {
        ""
    }
}

/// Remove ANSI colour codes.
pub fn strip_ansi(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            for n in chars.by_ref() {
                if n.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

pub fn tail(s: &str, n: usize) -> String {
    let chars: Vec<char> = s.trim().chars().collect();
    if chars.len() <= n {
        chars.into_iter().collect()
    } else {
        chars[chars.len() - n..].iter().collect()
    }
}

pub fn truncate_chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

pub fn slugify(s: &str, max: usize) -> String {
    let mut out = String::new();
    let mut dash = false;
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            dash = false;
        } else if !dash && !out.is_empty() {
            out.push('-');
            dash = true;
        }
        if out.len() >= max {
            break;
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "clip".into()
    } else {
        out
    }
}

/// 75.5 -> "1:15", 3725 -> "1:02:05"
pub fn hms(secs: f64) -> String {
    let t = secs.max(0.0).round() as u64;
    let (h, m, s) = (t / 3600, (t % 3600) / 60, t % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m}:{s:02}")
    }
}

pub fn now_hms() -> String {
    chrono::Local::now().format("%H:%M:%S").to_string()
}
