mod config;
mod downloads;
mod instagram;
mod llm;
mod pipeline;
mod transcript;
mod util;
mod video;
mod web;
mod youtube;

use clap::{Parser, Subcommand};
use pipeline::JobRequest;

#[derive(Parser)]
#[command(name = "reelmaker", about = "Turn a YouTube video into ready-to-post viral reels — free, local, no servers.")]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    /// Start the web app (default)
    Serve {
        /// Don't open the browser automatically
        #[arg(long)]
        no_browser: bool,
        /// Port to listen on (default from config.toml)
        #[arg(long)]
        port: Option<u16>,
    },
    /// Run the agent once from the command line
    Run {
        /// YouTube video URL
        #[arg(long)]
        url: String,
        /// Your channel goal / audience description
        #[arg(long)]
        goal: String,
        /// Number of reels (default from config.toml)
        #[arg(long)]
        count: Option<usize>,
        /// claude | ollama | auto
        #[arg(long)]
        provider: Option<String>,
        /// Upload every reel to YouTube when done
        #[arg(long)]
        youtube: bool,
        /// Upload every reel to Instagram when done
        #[arg(long)]
        instagram: bool,
        /// Source resolution to download, e.g. 720 or 1080 (default from config.toml)
        #[arg(long)]
        quality: Option<u32>,
        /// "sections" (only the reel parts, saves data) or "full"
        #[arg(long)]
        download_mode: Option<String>,
    },
}

#[tokio::main]
async fn main() {
    if let Err(e) = real_main().await {
        eprintln!("\nERROR: {e:#}\n");
        // keep the window open when double-clicked
        if std::env::args().len() <= 1 {
            eprintln!("Press Enter to close…");
            let _ = std::io::stdin().read_line(&mut String::new());
        }
        std::process::exit(1);
    }
}

async fn real_main() -> anyhow::Result<()> {
    // Always work from the folder that contains config.toml (the exe's project folder).
    if let Ok(exe) = std::env::current_exe() {
        for dir in exe.ancestors().skip(1) {
            if dir.join("Cargo.toml").exists() || dir.join("config.toml").exists() {
                let _ = std::env::set_current_dir(dir);
                break;
            }
        }
    }
    let cli = Cli::parse();
    let mut cfg = config::load()?;
    match cli.cmd.unwrap_or(Cmd::Serve { no_browser: false, port: None }) {
        Cmd::Serve { no_browser, port } => {
            if let Some(p) = port {
                cfg.port = p;
            }
            web::serve(cfg, !no_browser).await
        }
        Cmd::Run { url, goal, count, provider, youtube, instagram, quality, download_mode } => {
            std::fs::create_dir_all(&cfg.output_dir)?;
            let jobs = pipeline::load_history(&cfg);
            let req = JobRequest { url, goal, count, provider, auto_youtube: youtube, auto_instagram: instagram, quality, download_mode };
            let id = pipeline::create_job(&cfg, &jobs, &req)?;
            pipeline::run_job(jobs.clone(), id.clone(), req).await;
            let job = jobs.lock().unwrap()[&id].clone();
            println!("\nOutput folder: {}", cfg.output_dir.join(&id).display());
            for c in &job.clips {
                println!(
                    "  #{:<2} score {:>3.0}  {}  [{}]",
                    c.index + 1,
                    c.idea.overall_score,
                    c.idea.title,
                    c.folder
                );
            }
            if job.status != "done" {
                anyhow::bail!(job.error.unwrap_or_else(|| "job failed".into()));
            }
            Ok(())
        }
    }
}
