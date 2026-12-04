<div align="center">

# 🎬 Reel Maker

**Turn any YouTube video into ready-to-post vertical reels: picked by AI, captioned automatically, published with one click.**

Paste a link and describe your channel. Reel Maker finds the moments most likely to go viral *for your audience*, cuts them to 9:16, burns in animated word-by-word captions, writes titles, captions and hashtags, and can post straight to **YouTube Shorts** and **Instagram Reels**.

Runs entirely on your own computer. There are no servers, no hosting and no paid APIs beyond what you already have.

[![CI](https://github.com/sijo-lst/real-maker/actions/workflows/ci.yml/badge.svg)](https://github.com/sijo-lst/real-maker/actions/workflows/ci.yml)
[![Latest release](https://img.shields.io/github/v/release/sijo-lst/real-maker?sort=semver)](https://github.com/sijo-lst/real-maker/releases/latest)
[![License: GPL v3](https://img.shields.io/badge/License-GPLv3-blue.svg)](LICENSE)
![Rust](https://img.shields.io/badge/built%20with-Rust-orange?logo=rust)
![Platform](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-lightgrey)

**[⬇ Download the latest release](https://github.com/sijo-lst/real-maker/releases/latest)**: no Rust or build tools needed.

</div>

---

## 📑 Table of contents

1. [Features](#-features)
2. [How it works](#-how-it-works)
3. [Requirements](#-requirements)
4. [Quick start](#-quick-start)
5. [Using the web app](#-using-the-web-app)
6. [Command-line usage](#-command-line-usage)
7. [What you get (output files)](#-what-you-get-output-files)
8. [How clips are scored](#-how-clips-are-scored)
9. [Configuration reference (`config.toml`)](#%EF%B8%8F-configuration-reference-configtoml)
10. [Secrets & environment variables](#-secrets--environment-variables)
11. [Choosing the AI brain](#-choosing-the-ai-brain)
12. [YouTube auto-upload setup](#-youtube-auto-upload-setup)
13. [Instagram auto-upload setup](#-instagram-auto-upload-setup)
14. [Saving internet data](#-saving-internet-data)
15. [Local HTTP API](#-local-http-api)
16. [Project structure](#-project-structure)
17. [Development](#%EF%B8%8F-development)
18. [Troubleshooting & FAQ](#-troubleshooting--faq)
19. [Privacy & security](#-privacy--security)
20. [Copyright & responsible use](#%EF%B8%8F-copyright--responsible-use)
21. [License](#-license)

---

## ✨ Features

| | |
|---|---|
| 🧠 **AI clip picking** | Reads the full transcript and picks the best standalone moments, scored on **virality**, **total addressable market (TAM)** and **fit with your channel goal**. |
| ✂️ **Smart cutting** | Snaps every clip to word boundaries and complete sentences, so a clip never starts mid-word or ends mid-thought. Clips never overlap. |
| 📱 **Vertical 1080×1920** | Two layouts: **crop** (fills the screen, best for one speaker) or **blur** (full frame on a blurred background, so nothing is cut off). |
| 💬 **Animated captions** | Word-timed, burned-in captions with configurable size, font, words per line and uppercase. |
| ✍️ **Post copy included** | YouTube title and description, Instagram caption, 5–10 hashtags, and the AI's reasoning for every clip. |
| 🚀 **One-click publishing** | Upload to YouTube Shorts (OAuth) and Instagram Reels (Graph API) from the app, or automatically when a job finishes. |
| 🌍 **Any language** | Uses the video's own captions (uploaded or auto-generated) and prefers original-language tracks over machine translations. Post copy is written in the transcript's language. |
| 📉 **Data saver** | "Reel parts only" mode downloads just the seconds that become reels, typically **5–20× less data** than the full video. |
| ⬇️ **Video downloader** | A separate tab to save any video (144p–4K MP4) or audio only (M4A/MP3), with live progress, speed and time left. |
| 🔒 **Local & private** | Everything runs on your PC. Credentials stay in a local `.env`, never in the repo. |
| 🆓 **Free AI options** | Use your existing **Claude Code** login (best quality) or **Ollama** (fully offline). |

---

## 🔄 How it works

```mermaid
flowchart LR
    A[YouTube URL<br/>+ channel goal] --> B[yt-dlp:<br/>video info + captions]
    B --> C[Word-level<br/>transcript]
    C --> D[AI: Claude / Ollama<br/>find & score moments]
    D --> E[Refine: snap to words,<br/>enforce length, no overlap]
    E --> F[yt-dlp: download<br/>only those parts]
    F --> G[ffmpeg: 9:16 crop/blur<br/>+ burned captions]
    G --> H[reel.mp4 + post.txt]
    H --> I[YouTube Shorts]
    H --> J[Instagram Reels]
```

1. **Fetch.** `yt-dlp` reads the video's metadata and downloads its captions. No video is downloaded yet.
2. **Transcribe.** Captions are turned into word-level timestamps, saved as `words.json` plus readable transcripts.
3. **Pick.** The AI gets your channel goal and the timestamped transcript. It returns more candidates than you asked for, each with scores, a hook, titles, a caption and hashtags.
4. **Refine.** Candidates are re-ranked with a weighted score, trimmed or extended to your min/max length on sentence boundaries, and filtered for overlaps.
5. **Download.** Only the chosen sections are downloaded, or the full video once if you prefer.
6. **Render.** `ffmpeg` produces a 1080×1920 H.264/AAC MP4 with captions burned in.
7. **Publish.** Optional: upload to YouTube and/or Instagram, automatically or with a click.

---

## 📋 Requirements

| Tool | Why | Install |
|---|---|---|
| **Rust** (stable, 2021 edition) | Only if you build from source; release downloads don't need it | <https://rustup.rs> |
| **ffmpeg** | Cuts and renders reels | Windows: `winget install Gyan.FFmpeg` · macOS: `brew install ffmpeg` · Linux: `sudo apt install ffmpeg` |
| **yt-dlp** | Downloads captions and video | Windows: `winget install yt-dlp.yt-dlp` · macOS: `brew install yt-dlp` · Linux/any: `pip install -U yt-dlp` |
| **An AI brain** (one of these) | Picks the clips | **Claude Code**: <https://claude.com/claude-code>, then run `claude` once to log in · **Ollama**: <https://ollama.com>, then `ollama pull qwen2.5:14b` |

`ffmpeg` and `yt-dlp` must be on your `PATH`, or you can set their full paths in `config.toml` under `[tools]`.

Check everything is installed:

```bash
cargo --version
ffmpeg -version
yt-dlp --version
claude --version      # or: ollama --version
```

> **Platform note:** Reel Maker is developed and tested on **Windows** and includes a double-click launcher. It's plain Rust with no Windows-only dependencies, so it also builds and runs on macOS and Linux with `cargo run --release`.

---

## 🚀 Quick start

### Option A: download a ready-to-run release *(easiest)*

1. Install the [requirements](#-requirements): **ffmpeg**, **yt-dlp**, and **Claude Code** or **Ollama**. You don't need Rust.
2. Download the archive for your computer from the **[latest release](https://github.com/sijo-lst/real-maker/releases/latest)**:

   | Your computer | File |
   |---|---|
   | Windows 10/11 (64-bit) | `reelmaker-<version>-windows-x64.zip` |
   | macOS Apple Silicon (M1/M2/M3/M4) | `reelmaker-<version>-macos-arm64.tar.gz` |
   | macOS Intel | `reelmaker-<version>-macos-x64.tar.gz` |
   | Linux (64-bit) | `reelmaker-<version>-linux-x64.tar.gz` |

3. Extract it anywhere, for example your Desktop.
4. Start it:
   - **Windows:** double-click **`Start Reel Maker.bat`**. If SmartScreen warns you, click *More info → Run anyway*.
   - **macOS / Linux:** open a terminal in the folder and run `./start.sh`.
     On macOS, if it's blocked because it isn't notarized, run `xattr -dr com.apple.quarantine .` in the folder first.
5. Your browser opens at **<http://127.0.0.1:8787>**. Continue at [Make your first reels](#make-your-first-reels).

Each archive contains the app, `config.toml`, `.env.example`, a launcher, and this README. A `.sha256` checksum file is published next to every archive.

The launcher warns you if `ffmpeg` or `yt-dlp` can't be found.

### Option B: build from source

#### 1. Get the code

```bash
git clone https://github.com/sijo-lst/real-maker.git
cd real-maker
```

#### 2. (Optional) add your upload credentials

Only needed if you want to post to YouTube or Instagram from the app. Making reels works without it.

```bash
cp .env.example .env      # Windows: copy .env.example .env
```

Then fill in the values. See [YouTube setup](#-youtube-auto-upload-setup) and [Instagram setup](#-instagram-auto-upload-setup).

#### 3. Run it

**Windows:** double-click **`Start Reel Maker.bat`**. The first run builds the app, which takes a few minutes once. After that it starts instantly.

**macOS / Linux / any terminal:**

```bash
cargo run --release
```

A terminal window stays open (that's the app) and your browser opens at **<http://127.0.0.1:8787>**.

### Make your first reels

1. Paste a YouTube link and click **Check video**.
2. Describe your **channel goal** in a sentence or two (at least 10 characters): niche, audience and tone. It's remembered for next time.
   > *e.g. "A personal-finance channel for 22–35 year olds. Goal: grow followers with practical money lessons, mindset shifts and surprising facts. Tone: motivating, no jargon."*
3. Pick the number of reels, the AI brain, the source quality and the download mode.
4. Click **✨ Find & make reels** and watch the live log.
5. When it's done, each reel appears as a card with a preview, scores, hook, captions, hashtags and **Post** buttons.

---

## 🖥 Using the web app

The app has three tabs:

### ✨ Make Reels
- Paste a link and click **Check video** to see the title, length, transcript language and a **data estimate** before anything downloads.
- Choose per job: **number of reels**, **AI brain** (Claude / Auto / Ollama), **source quality** and **download mode** (reel parts or full video).
- **Your reel jobs** lists past jobs. They're reloaded from disk, so history survives restarts.
- Each finished clip card has a video preview, its **overall / virality / TAM / goal-fit scores**, the hook, the post text, and **Post to YouTube** / **Post to Instagram** buttons.
- Tick **auto-upload** to publish every reel as soon as the job finishes.

### ⬇ Download Video
- Paste a link, click **Show formats**, and pick a quality (144p–4K MP4) or **audio only** (M4A / MP3).
- File sizes are shown before you download. Progress, speed and time left update live.
- Files are saved to `output/downloads/`.

### ⚙ Settings
Change common settings without opening `config.toml`. Changes are written back into the file and its comments are kept.

| Section | Settings |
|---|---|
| **Bandwidth & downloads** | Download mode, max resolution (360p–4K), speed limit, parallel connections, retries, keep downloaded source |
| **AI** | Default AI brain, Claude model (Default / Sonnet / Opus / Haiku), Ollama model |
| **Reels** | Default reels per video, min / max reel length |
| **Video** | Layout (crop / blur), captions on/off, uppercase, words on screen at once, caption size, video quality |
| **Publishing** | YouTube visibility (public / unlisted / private), YouTube category, add `#Shorts`, credit source, Instagram share to feed |

> Credentials are **never** shown or editable in the web UI. They live only in `.env` or your environment.

---

## ⌨ Command-line usage

The same agent works without the browser.

```text
reelmaker [COMMAND]

Commands:
  serve   Start the web app (default when no command is given)
  run     Run the agent once from the command line
```

### `serve`

| Option | Description |
|---|---|
| `--no-browser` | Don't open the browser automatically |
| `--port <PORT>` | Port to listen on (default: `port` in `config.toml`, 8787) |

### `run`

| Option | Required | Description |
|---|---|---|
| `--url <URL>` | ✅ | YouTube video URL |
| `--goal <TEXT>` | ✅ | Your channel goal / audience description |
| `--count <N>` | | Number of reels (default: `clip_count`) |
| `--provider <P>` | | `claude`, `ollama` or `auto` |
| `--quality <H>` | | Source resolution to download, e.g. `720` or `1080` |
| `--download-mode <M>` | | `sections` (only the reel parts) or `full` |
| `--youtube` | | Upload every reel to YouTube when done |
| `--instagram` | | Upload every reel to Instagram when done |

### Examples

```bash
# Build once
cargo build --release

# Start the web app on another port without opening a browser
./target/release/reelmaker serve --no-browser --port 9000

# Make 5 reels at 720p, downloading only the needed parts
./target/release/reelmaker run \
  --url "https://www.youtube.com/watch?v=VIDEO_ID" \
  --goal "Self-improvement channel for students. Funny, relatable, shareable." \
  --count 5 --quality 720 --download-mode sections

# Fully offline AI, then auto-post everywhere
./target/release/reelmaker run --url "https://youtu.be/VIDEO_ID" --goal "..." \
  --provider ollama --youtube --instagram
```

On Windows use `target\release\reelmaker.exe`. When finished, `run` prints the output folder and a ranked list of clips with their scores.

---

## 📦 What you get (output files)

Every job gets its own timestamped folder:

```text
output/
├── 20261204-123347/                 ← one job
│   ├── job.json                     job state, log and results (reloaded on restart)
│   ├── transcript.txt               plain transcript
│   ├── transcript_timestamped.txt   transcript with [start → end] times
│   ├── words.json                   word-level timestamps
│   ├── captions.<lang>.json3        raw captions from YouTube
│   ├── prompt.txt                   exact prompt sent to the AI
│   ├── ai_reply.txt                 raw AI reply
│   ├── clips.json                   final chosen clips with scores
│   ├── source.<ext>                 full source video (full mode only)
│   └── clips/
│       ├── 01_<slug>/
│       │   ├── reel.mp4             ✅ 1080×1920 reel with captions, ready to post
│       │   ├── post.txt             ✅ titles, description, caption, hashtags, AI reasoning
│       │   ├── meta.json            same data, machine-readable
│       │   ├── captions.ass         subtitle file used for burn-in
│       │   └── section.mp4          downloaded source part (sections mode)
│       └── 02_<slug>/ …
└── downloads/                       files from the "Download Video" tab
```

Each clip's `meta.json` has this shape:

```json
{
  "title": "short internal name",
  "start": 123.4, "end": 168.9,
  "hook": "the first sentence viewers hear",
  "why_viral": "one or two sentences",
  "target_audience": "who will share this",
  "virality_score": 88, "tam_score": 75, "goal_fit_score": 90, "overall_score": 85,
  "youtube_title": "…", "youtube_description": "…",
  "caption": "…", "hashtags": ["#example"]
}
```

---

## 📊 How clips are scored

The AI rates every candidate from 0 to 100 on three axes:

| Score | Measures |
|---|---|
| **Virality** | Hook strength in the first 3 seconds, curiosity gap, emotion (surprise, humor, outrage, awe), bold claims, quotability, payoff, re-watch and share potential |
| **TAM** | Total addressable market: how many Shorts/Reels viewers care about the topic. Universal topics (money, health, relationships, career, psychology) score high; niche jargon scores low |
| **Goal fit** | How well the clip serves *your* channel goal and attracts your ideal viewer |

Reel Maker then computes its own ranking score:

```text
overall = 0.45 × virality + 0.30 × TAM + 0.25 × goal_fit
```

…and keeps the top clips that:
- start and end on word boundaries, preferring complete sentences
- fall between `min_clip_seconds` and `max_clip_seconds`, trimmed or extended on sentence ends if needed
- don't overlap any higher-ranked clip

The AI is asked for about 1.5× as many candidates as you request, so there's room to drop weak or overlapping ones.

---

## ⚙️ Configuration reference (`config.toml`)

`config.toml` sits in the project root and is safe to commit, because it holds **no secrets**. If it's missing, the app recreates it with defaults on first run. Changes apply to the next job or upload; changing `port` needs a restart.

### General

| Key | Default | Description |
|---|---|---|
| `port` | `8787` | Web app port |
| `output_dir` | `"output"` | Where jobs and reels are saved |
| `clip_count` | `5` | Default number of reels per video |
| `min_clip_seconds` | `20` | Shortest reel length |
| `max_clip_seconds` | `60` | Longest reel length |

### `[ai]`

| Key | Default | Description |
|---|---|---|
| `provider` | `"claude"` | `claude`, `ollama`, or `auto` (Claude first, Ollama as fallback) |
| `claude_command` | `"claude"` | Claude Code executable |
| `claude_model` | `""` | Empty = Claude Code default; or `sonnet`, `opus`, `haiku` |
| `ollama_url` | `"http://localhost:11434"` | Ollama server |
| `ollama_model` | `"qwen2.5:14b"` | Any pulled Ollama model |
| `ollama_num_ctx` | `32768` | Context window; long videos need a large one |
| `timeout_secs` | `900` | Max time to wait for the AI |

### `[video]`

| Key | Default | Description |
|---|---|---|
| `layout` | `"crop"` | `crop` (fill the screen, cut the sides) or `blur` (full frame on a blurred background) |
| `captions` | `true` | Burn in captions |
| `caption_uppercase` | `true` | UPPERCASE captions |
| `caption_words_per_line` | `3` | Words on screen at once |
| `caption_font` | `"Arial"` | Any installed font |
| `caption_font_size` | `84` | Font size on the 1080×1920 canvas |
| `crf` | `20` | Quality, 18–26: lower = better and bigger |

### `[download]`

| Key | Default | Description |
|---|---|---|
| `mode` | `"sections"` | `sections` (only the reel parts) or `full` (whole video once) |
| `max_height` | `1080` | Max source resolution: 360, 480, 720, 1080, 1440 or 2160 |
| `rate_limit` | `""` | Speed cap such as `"500K"` or `"2M"`; empty = unlimited |
| `concurrent_fragments` | `1` | Parallel connections (1 = gentle, 4–8 = faster) |
| `retries` | `10` | Retries on network errors |
| `keep_source` | `true` | Keep downloaded source video after rendering |

### `[tools]`

| Key | Default | Description |
|---|---|---|
| `yt_dlp` | `"yt-dlp"` | yt-dlp executable or full path |
| `ffmpeg` | `"ffmpeg"` | ffmpeg executable or full path |
| `yt_dlp_extra_args` | `[]` | Extra yt-dlp args, e.g. `["--cookies-from-browser", "chrome"]` |
| `preferred_languages` | `["en"]` | Caption languages to prefer when several exist |

### `[youtube]`

| Key | Default | Description |
|---|---|---|
| `privacy_status` | `"public"` | `public`, `unlisted` or `private` |
| `category_id` | `"22"` | 22 People & Blogs · 27 Education · 24 Entertainment · 20 Gaming · 23 Comedy · 26 Howto & Style · 28 Science & Tech · 17 Sports · 10 Music · 25 News & Politics |
| `add_shorts_tag` | `true` | Add `#Shorts` to titles |
| `credit_source` | `true` | Add "Source: <original video>" to the description |

### `[instagram]`

| Key | Default | Description |
|---|---|---|
| `graph_version` | `"v23.0"` | Meta Graph API version |
| `share_to_feed` | `true` | Also show the reel in your main feed |

---

## 🔐 Secrets & environment variables

Credentials are **only** read from environment variables or a local **`.env`** file, **never** from `config.toml`. If someone pastes a secret into `config.toml`, it's ignored.

| Variable | Used for |
|---|---|
| `YOUTUBE_CLIENT_ID` | Google OAuth client ID (Desktop app) |
| `YOUTUBE_CLIENT_SECRET` | Google OAuth client secret |
| `INSTAGRAM_USER_ID` | Instagram professional account ID |
| `INSTAGRAM_ACCESS_TOKEN` | Long-lived Meta Graph API token |

- **`.env`** sits in the project root (copy it from `.env.example`). It's git-ignored.
- **Real environment variables take precedence** over `.env`, which is handy for CI or shared machines.
- After you connect YouTube, the OAuth refresh token is stored in **`secrets/youtube_token.json`**, which is also git-ignored.

```ini
# .env
YOUTUBE_CLIENT_ID=xxxx.apps.googleusercontent.com
YOUTUBE_CLIENT_SECRET=GOCSPX-xxxx
INSTAGRAM_USER_ID=1784xxxxxxxxxxxx
INSTAGRAM_ACCESS_TOKEN=EAAG....
```

---

## 🧠 Choosing the AI brain

| Provider | Cost | Quality | Notes |
|---|---|---|---|
| `claude` *(default)* | Free with your Claude Code login | ⭐ Best | Install Claude Code and run `claude` once to log in. Pick a model in Settings: Sonnet is faster, Opus is smartest. |
| `ollama` | Free, fully offline | OK | `ollama pull qwen2.5:14b` (≈9 GB). On smaller PCs use `qwen2.5:7b`. Keep `ollama_num_ctx` large for long videos. |
| `auto` | — | — | Tries Claude, falls back to Ollama if Claude fails |

You can switch per job in the web app or with `--provider` on the command line. The exact prompt and raw reply are saved in every job folder (`prompt.txt`, `ai_reply.txt`) so you can inspect or tweak them.

---

## ▶️ YouTube auto-upload setup

*One-time, about 15 minutes, free.*

<details>
<summary><b>Step-by-step guide</b></summary>

1. Go to <https://console.cloud.google.com/> and create a project (e.g. "Reel Maker").
2. **APIs & Services → Library** → search **YouTube Data API v3** → **Enable**.
3. **APIs & Services → OAuth consent screen** (or "Google Auth Platform"):
   - User type **External**; fill in the app name and your email.
   - Under **Audience / Test users**, add your own Google account.
   - Tip: click **Publish app** ("In production"), otherwise Google logs you out every 7 days. You'll see an "unverified app" warning when connecting. Click *Advanced → Go to app*, which is fine for personal use.
4. **Credentials → Create credentials → OAuth client ID** → type **Desktop app** → Create.
5. Put the **Client ID** and **Client secret** into `.env`:
   ```ini
   YOUTUBE_CLIENT_ID=xxxx.apps.googleusercontent.com
   YOUTUBE_CLIENT_SECRET=GOCSPX-xxxx
   ```
6. Restart Reel Maker, click **YouTube: click to connect** (top right), and sign in with the channel's account.

The app only asks for the `youtube.upload` scope. The OAuth redirect goes to `http://127.0.0.1:<port>/oauth/youtube/callback`, which is handled locally.

</details>

**Good to know**
- Google locks videos uploaded by *new, unaudited* API projects as **private**. To post publicly, submit the free **YouTube API audit form**: <https://support.google.com/youtube/contact/yt_api_form>. Until it's approved, uploads land as private in YouTube Studio.
- The free quota is 10,000 units per day and one upload costs 1,600, so that's about **6 uploads per day**.
- Vertical videos under 3 minutes are treated as Shorts automatically.

---

## 📸 Instagram auto-upload setup

*One-time, about 20 minutes, free. Requires an Instagram **Professional account (Business or Creator)** linked to a **Facebook Page**.*

<details>
<summary><b>Step-by-step guide</b></summary>

1. In the Instagram app go to Settings → Account type and switch to **Professional**. Link it to a Facebook Page (Instagram Settings → Accounts Center, or Facebook Page settings → Linked accounts).
2. Go to <https://developers.facebook.com/> → **My Apps → Create app** → use case **"Manage messaging & content on Instagram"** (or type *Business*).
3. Open the **Graph API Explorer** (<https://developers.facebook.com/tools/explorer/>):
   - Select your app, click **Generate Access Token**, and grant `instagram_basic`, `instagram_content_publish`, `pages_show_list`, `pages_read_engagement` and `business_management`.
   - Run `me/accounts?fields=name,instagram_business_account`.
   - Copy `instagram_business_account → id`. That's your user ID.
4. Make the token long-lived (60 days) in the **Access Token Debugger** (<https://developers.facebook.com/tools/debug/accesstoken/>) → **Extend Access Token**.
5. Put both into `.env`:
   ```ini
   INSTAGRAM_USER_ID=1784xxxxxxxxxxxx
   INSTAGRAM_ACCESS_TOKEN=EAAG....
   ```
6. Restart Reel Maker.

</details>

**Good to know**
- Repeat step 4 about every **55 days**. When uploads start failing with "token expired", that's why.
- Instagram allows about **50 API posts per 24 hours**.
- Reels are uploaded straight from your PC using Meta's resumable upload, so no public hosting is needed.

---

## 📉 Saving internet data

| Setting | Effect |
|---|---|
| **Download mode: Reel parts only** *(default)* | Downloads only the seconds that become reels. Typically **5–20× less data**: 2 reels from a 14-minute talk used 9 MB instead of 72 MB. If a part download fails, the app switches to a full download automatically. |
| **Download mode: Full video** | Downloads the whole video once and cuts every reel from it. Uses more data, but is faster when you make many reels from one video. |
| **Max resolution** | 720p is plenty for most reels and uses about half the data of 1080p. |
| **Speed limit** | Caps download speed so your connection stays usable for others. |
| **Parallel connections** | 1 is gentle; 4–8 is faster but bursty. |
| **Keep downloaded source** | Turn off to delete source files after rendering and save disk space. |

---

## 🔌 Local HTTP API

The web UI is a single page backed by a small JSON API on `http://127.0.0.1:<port>`. You can script against it too.

| Method | Endpoint | Description |
|---|---|---|
| `GET` | `/api/status` | Provider, defaults, YouTube/Instagram configured or connected, output dir, download settings |
| `GET` | `/api/jobs` | List jobs |
| `POST` | `/api/jobs` | Start a job: `{"url", "goal", "count?", "provider?", "auto_youtube?", "auto_instagram?", "quality?", "download_mode?"}` |
| `GET` | `/api/jobs/:id` | Job details, live log and clips |
| `POST` | `/api/jobs/:id/clips/:idx/upload` | Upload one clip: `{"platform": "youtube"}` or `{"platform": "instagram"}` (`idx` is 0-based) |
| `GET` | `/api/formats?url=…` | Available download formats and sizes for a video |
| `GET` / `POST` | `/api/settings` | Read or update UI-editable settings (secrets excluded) |
| `GET` / `POST` | `/api/downloads` | List or start "Download Video" jobs |
| `GET` | `/oauth/youtube/start`, `/oauth/youtube/callback` | YouTube OAuth flow |

Example:

```bash
curl -X POST http://127.0.0.1:8787/api/jobs \
  -H "Content-Type: application/json" \
  -d '{"url":"https://www.youtube.com/watch?v=VIDEO_ID","goal":"Finance tips for students","count":3}'
```

> The server binds to `127.0.0.1` only, so it isn't reachable from other machines.

---

## 🗂 Project structure

```text
.
├── src/
│   ├── main.rs          CLI entry point (serve / run)
│   ├── config.rs        config.toml loading, defaults, .env / env-var secrets, settings API
│   ├── pipeline.rs      the agent: transcript → AI → refine → download → render → upload
│   ├── transcript.rs    yt-dlp metadata + captions → word-level timestamps
│   ├── llm.rs           prompt building, Claude Code / Ollama calls, JSON parsing
│   ├── video.rs         formats, downloads, ASS captions, ffmpeg rendering
│   ├── downloads.rs     "Download Video" tab backend
│   ├── youtube.rs       OAuth + resumable upload to YouTube
│   ├── instagram.rs     Graph API resumable Reels upload
│   ├── web.rs           axum web server + JSON API
│   └── util.rs          process helpers, friendly errors, formatting
├── web/index.html       the single-page web UI (embedded in the binary)
├── config.toml          settings (no secrets)
├── .env.example         template for credentials → copy to .env
├── Start Reel Maker.bat Windows one-click launcher (builds from source on first run)
├── packaging/           launchers shipped inside release archives
├── .github/workflows/   CI and release pipelines
├── SETUP.md             short non-technical setup guide
└── Cargo.toml
```

---

## 🛠️ Development

```bash
cargo build              # debug build
cargo build --release    # optimized build → target/release/reelmaker
cargo run -- serve --no-browser
cargo clippy             # lints
cargo fmt                # formatting
```

- `web/index.html` is embedded into the binary at compile time, so **rebuild after editing it**.
- The app always works from the folder that contains `config.toml` or `Cargo.toml`, so you can launch the binary from anywhere.
- **CI** (`.github/workflows/ci.yml`) builds and tests on Windows, macOS and Linux for every push to `main` and every pull request.
- **Releases** (`.github/workflows/release.yml`): bump `version` in `Cargo.toml`, commit, then push a tag:
  ```bash
  git tag v0.1.0
  git push origin v0.1.0
  ```
  GitHub Actions builds Windows x64, Linux x64, macOS arm64 and macOS x64 archives with SHA-256 checksums and publishes them as a GitHub Release. You can re-run it for an existing tag from **Actions → Release → Run workflow**.
- Contributions are welcome. Please open an issue first for larger changes, and never commit `.env`, `secrets/` or `output/`.

---

## 🩺 Troubleshooting & FAQ

| Problem | Fix |
|---|---|
| **"Sign in to confirm you're not a bot"** | In `config.toml` set `yt_dlp_extra_args = ["--cookies-from-browser", "chrome"]` (or `"edge"`, `"firefox"`) |
| **Downloads suddenly fail** | Update yt-dlp: `yt-dlp -U` (or `pip install -U yt-dlp`). YouTube changes often. |
| **"This video has no captions"** | That video has no transcript on YouTube; try another video |
| **"Could not start … Is it installed and on PATH?"** | Install the missing tool, or set its full path in `[tools]` |
| **Claude fails** | Open a terminal, run `claude` once, and log in. Or switch to `ollama` / `auto`. |
| **Ollama gives bad or empty results** | Use a bigger model (`qwen2.5:14b`) and keep `ollama_num_ctx` at 32768 or more |
| **Captions cover faces / people get cut off** | Set `layout = "blur"` in `[video]` |
| **Reels too long or short** | Adjust `min_clip_seconds` / `max_clip_seconds` |
| **"Port 8787 is busy"** | Reel Maker is already running. Close it, or change `port` / use `--port` |
| **YouTube uploads are private** | Your API project isn't audited yet; see [YouTube setup](#-youtube-auto-upload-setup) |
| **Instagram "token expired"** | Extend the access token again (every ~55 days) and update `.env` |
| **YouTube asks to sign in every week** | Publish your OAuth consent screen ("In production") |

**Does it cost anything?** No. It uses free tools, free API quotas, and either your existing Claude Code login or a local Ollama model.

**Does it need a GPU?** Not for rendering. Ollama runs much faster with a GPU; Claude needs none.

**Can I re-render with different caption settings?** Yes. Change the settings in ⚙ Settings and run the video again. Each run is a new job with its own folder, so the video is fetched again (only the clip parts in *sections* mode).

---

## 🔒 Privacy & security

- Everything runs locally. Videos, transcripts and reels never leave your machine, except for the transcript sent to your chosen AI (Claude, or nowhere with Ollama) and the uploads you ask for.
- Credentials come only from `.env` or environment variables, and the YouTube token is stored in `secrets/`. Both are git-ignored, and secrets are never shown in the web UI or its API.
- The web server listens on `127.0.0.1` only.

---

## ⚖️ Copyright & responsible use

Only post clips from videos **you own or have permission to use**. Re-uploading other creators' content can get your channels struck or banned. By default the description credits the source video (`credit_source = true`), but **a credit is not a license**. You are responsible for complying with YouTube's, Instagram's and Meta's terms of service and with copyright law in your country.

---

## 📄 License

Released under the **GNU General Public License v3.0**; see [LICENSE](LICENSE).

Built with [Rust](https://www.rust-lang.org/), [axum](https://github.com/tokio-rs/axum), [yt-dlp](https://github.com/yt-dlp/yt-dlp) and [FFmpeg](https://ffmpeg.org/).
