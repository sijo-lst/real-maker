# Reel Maker — Setup & Use Guide

Turn any YouTube video into ready-to-post vertical reels. AI picks the moments with the best
**virality** and **TAM** (how big the audience is) for **your channel goal**, then the agent
cuts them, adds animated captions, and can post them to YouTube Shorts and Instagram Reels.

Everything runs on your PC. No servers, no hosting, no subscriptions beyond what you already have.

---

## 1. Start it

Double-click **`Start Reel Maker.bat`**. A black window opens (keep it open) and your browser
opens at **http://127.0.0.1:8787**.

1. Paste a YouTube link.
2. Describe your channel goal (niche, audience, tone). It's remembered for next time.
3. Choose how many reels (default 10) and click **Find & make reels**.

Results appear as cards: video preview, scores, hook, captions, hashtags, and **Post** buttons.
All files are saved in `output\<date-time>\clips\` — each clip folder contains:

| File | What it is |
|---|---|
| `reel.mp4` | 1080×1920 vertical video with burned-in captions, ready to post |
| `post.txt` | YouTube title + description, Instagram caption, hashtags, and the AI's reasoning |
| `meta.json` | Same data, machine-readable |

Command-line version (same agent, no browser):

```
target\release\reelmaker.exe run --url "https://youtu.be/..." --goal "my channel goal" --count 10 --quality 720 --download-mode sections --youtube --instagram
```

### The three tabs

| Tab | What it does |
|---|---|
| **✨ Make Reels** | Paste a link to see the video, its transcript language and a **data estimate**. Pick the **source quality** and the **download mode** per job. |
| **⬇ Download Video** | Save any YouTube video to your PC. Click **Show formats**, then pick a quality (144p–4K MP4) or **audio only** (M4A/MP3). Sizes are shown before you download, and progress, speed and ETA show live. Files go to `output\downloads\`. |
| **⚙ Settings** | Change everything below without opening `config.toml`. Logins and tokens stay in `.env` / `secrets\`. |

### Saving internet data (Settings → Bandwidth & downloads)

| Setting | What it does |
|---|---|
| **Download mode: Reel parts only** (default) | Downloads only the seconds that become reels, not the whole video. Typically **5–20× less data**. Example: 2 reels from a 14-minute talk used 9 MB instead of 72 MB. |
| **Download mode: Full video** | Downloads everything once. Uses more data, but re-making reels needs no new download. |
| **Max resolution** | 720p is enough for most reels and uses about half the data of 1080p. Use 1080p+ only for very detailed footage. |
| **Speed limit** | Caps download speed (e.g. 1 MB/s) so your internet stays usable for others. |
| **Parallel connections** | 1 is gentle on the network; 4–8 is faster but uses your full bandwidth in bursts. |
| **Keep downloaded source** | Off = delete source videos after reels are made, to save disk space. |

## 2. Choose the AI brain (`config.toml` → `[ai]`)

| provider | Cost | Quality | Notes |
|---|---|---|---|
| `claude` (default) | Free (uses your Claude Code login) | Best | Needs `claude` logged in once |
| `ollama` | Free, offline | OK | Run once: `ollama pull qwen2.5:14b` (≈9 GB). Smaller PCs: `qwen2.5:7b` |
| `auto` | — | — | Tries Claude, falls back to Ollama |

You can also switch per job in the web page.

## 3. YouTube auto-upload (one-time, ~15 min, free)

1. Go to <https://console.cloud.google.com/> → create a project (e.g. "Reel Maker").
2. **APIs & Services → Library** → search **YouTube Data API v3** → **Enable**.
3. **APIs & Services → OAuth consent screen** (or "Google Auth Platform"):
   - User type **External**, fill app name + your email.
   - Under **Audience / Test users**, add your own Google account.
   - Tip: click **Publish app** ("In production"). Otherwise Google logs you out every 7 days.
     You'll see an "unverified app" warning when connecting — click *Advanced → Go to app*. That's fine for personal use.
4. **Credentials → Create credentials → OAuth client ID** → type **Desktop app** → Create.
5. Copy `.env.example` to `.env` (same folder) and put the **Client ID** and **Client secret** there:
   ```ini
   YOUTUBE_CLIENT_ID=xxxx.apps.googleusercontent.com
   YOUTUBE_CLIENT_SECRET=GOCSPX-xxxx
   ```
   (System environment variables with the same names also work and take precedence over `.env`.)
6. In Reel Maker click **YouTube: click to connect** (top-right) and sign in with the channel's account.

**Important YouTube limits**
- Google locks videos uploaded by *new, unaudited* API projects as **private**. To post
  publicly, submit the free **YouTube API audit form**: <https://support.google.com/youtube/contact/yt_api_form>.
  Until approved, uploads land as private in YouTube Studio.
- The free quota is 10,000 units/day. One upload costs 1,600, so about **6 uploads per day**.
- Vertical videos under 3 minutes are treated as Shorts automatically; `#Shorts` is added to titles.

## 4. Instagram auto-upload (one-time, ~20 min, free)

Requirements: an Instagram **Professional account (Business or Creator)** linked to a **Facebook Page**.

1. In the Instagram app: Settings → Account type → switch to **Professional**. Then link it to a Facebook Page
   (Instagram Settings → Accounts Center, or Facebook Page settings → Linked accounts).
2. Go to <https://developers.facebook.com/> → **My Apps → Create app** → use case
   **"Manage messaging & content on Instagram"** (or type *Business*) → create.
3. Open **Graph API Explorer** (<https://developers.facebook.com/tools/explorer/>):
   - Select your app, click **Generate Access Token**, and grant these permissions:
     `instagram_basic`, `instagram_content_publish`, `pages_show_list`, `pages_read_engagement`, `business_management`.
   - Run this query: `me/accounts?fields=name,instagram_business_account`
   - Copy the `instagram_business_account` → `id` value. That's your **ig_user_id**.
4. Make the token long-lived (60 days): open the **Access Token Debugger**
   (<https://developers.facebook.com/tools/debug/accesstoken/>), paste the token, and click **Extend Access Token**.
5. Put both into `.env`:
   ```ini
   INSTAGRAM_USER_ID=1784xxxxxxxxxxxx
   INSTAGRAM_ACCESS_TOKEN=EAAG....
   ```
6. Repeat step 4 about every 55 days. When uploads start failing with "token expired", that's why.

Limits: Instagram allows about 50 API posts per 24 hours. Reels are uploaded directly from your PC
(Meta's resumable upload), so no hosting is needed.

## 5. Troubleshooting

| Problem | Fix |
|---|---|
| "Sign in to confirm you're not a bot" | In `config.toml`: `yt_dlp_extra_args = ["--cookies-from-browser", "chrome"]` (or `"edge"`, `"firefox"`) |
| Downloads suddenly fail | Update yt-dlp: `yt-dlp -U` |
| "This video has no captions" | That video has no transcript on YouTube. Try another video |
| Claude fails | Open a terminal, run `claude` once, and log in |
| Captions cover faces / people get cut off | `layout = "blur"` in `[video]` shows the full frame on a blurred background |
| Want longer or shorter reels | `min_clip_seconds` / `max_clip_seconds` in `config.toml` |

Everything secret is kept out of git: API credentials live in `.env` (or system environment variables),
and the YouTube login token in the `secrets\` folder. `.env`, `secrets\` and `output\` are in
`.gitignore`. `config.toml` holds no secrets (credentials are never read from it), so it is safe to commit.

## 6. Copyright note

Only post clips from videos you own or have permission to use. Re-uploading other creators'
content can get your channels striked. By default the description credits the source video
(`credit_source = true`), but a credit is not a license.
