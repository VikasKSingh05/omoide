use clap::{Args, Parser, Subcommand};
use omoide_core::mcp;
use omoide_core::store::now_ms;
use omoide_core::{ForegroundProvider, Settings, Store};
use omoide_windows::WindowsForegroundProvider;

#[derive(Parser)]
#[command(name = "omoide", version = omoide_core::VERSION, about = "Local clipboard search")]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Search clips by what was in them.
    Find(FindArgs),
    /// List the newest clips.
    Recent {
        #[arg(short = 'n', long, default_value_t = 20)]
        limit: usize,
    },
    /// Show index statistics.
    Stats,
    /// Pin or unpin a clip.
    Pin {
        clip_id: i64,
        #[arg(long)]
        unpin: bool,
    },
    /// Delete a clip.
    Rm { clip_id: i64 },
    /// Start the read-only MCP server on stdio.
    Mcp,
}

#[derive(Args)]
struct FindArgs {
    /// Words, or filters like app:chrome kind:image.
    query: String,
    #[arg(short = 'n', long, default_value_t = 20)]
    limit: usize,
    #[arg(long)]
    json: bool,
    #[arg(long)]
    app: Option<String>,
    /// Only clips from the last N days.
    #[arg(long)]
    since: Option<i64>,
}

fn open_store() -> Result<(Store, Settings), String> {
    let settings = Settings::load();
    let store = Store::open(settings.db_path(), settings.blobs_dir())?;
    store.cleanup(settings.retention_days)?;
    Ok((store, settings))
}

fn relative(timestamp: i64) -> String {
    let seconds = (now_ms().saturating_sub(timestamp) / 1000).max(0);
    if seconds < 60 {
        format!("{seconds}s ago")
    } else if seconds < 3_600 {
        format!("{}m ago", seconds / 60)
    } else if seconds < 86_400 {
        format!("{}h ago", seconds / 3_600)
    } else {
        format!("{}d ago", seconds / 86_400)
    }
}

fn find(args: FindArgs) -> Result<(), String> {
    let (store, _) = open_store()?;
    let mut raw = args.query.clone();
    if let Some(app) = args.app.filter(|value| !value.is_empty()) {
        raw.push_str(&format!(" app:{app}"));
    }
    if let Some(days) = args.since.filter(|value| *value > 0) {
        raw.push_str(&format!(" since:{days}d"));
    }
    let hits = store.search(&raw, args.limit.max(1), "", now_ms(), Default::default())?;

    if args.json {
        println!(
            "{}",
            serde_json::to_string_pretty(&hits).map_err(|error| error.to_string())?
        );
        return Ok(());
    }
    if hits.is_empty() {
        println!("No matching clips.");
        return Ok(());
    }

    println!(
        "{:<6} {:<12} {:<18} {:<6} Text",
        "ID", "When", "Source", "Kind"
    );
    for hit in hits {
        let text = hit.snippet.replace('\n', " ");
        let text = if hit.clip.pinned {
            format!("PIN {text}")
        } else {
            text
        };
        println!(
            "{:<6} {:<12} {:<18} {:<6} {}",
            hit.clip.id,
            relative(hit.clip.created_at),
            truncate(&hit.clip.source_app, 18).if_empty("-"),
            hit.clip.kind,
            truncate(&text, 90)
        );
    }
    Ok(())
}

fn recent(limit: usize) -> Result<(), String> {
    let (store, _) = open_store()?;
    for clip in store.recent(limit.max(1))? {
        let text = clip.text.replace(['\r', '\n'], " ");
        println!(
            "{:>6}  {:<10}  {:<18}  {:?}",
            clip.id,
            relative(clip.created_at),
            truncate(&clip.source_app, 18).if_empty("-"),
            truncate(&text, 100)
        );
    }
    Ok(())
}

fn stats() -> Result<(), String> {
    let (store, _) = open_store()?;
    let stats = store.stats()?;
    println!("total: {}", stats.total);
    println!("text: {}", stats.text);
    println!("image: {}", stats.image);
    println!("blocked: {}", stats.blocked);
    println!(
        "oldest_day: {}",
        stats.oldest_day.unwrap_or_else(|| "-".to_owned())
    );
    Ok(())
}

fn with_store(action: impl FnOnce(&Store) -> Result<(), String>) -> Result<(), String> {
    let (store, _) = open_store()?;
    action(&store)
}

fn serve_mcp() -> Result<(), String> {
    let (store, settings) = open_store()?;
    if !mcp::enabled(&settings) {
        return Err(
            "MCP access is disabled. Enable it in Omoide -> Settings, or set OMOIDE_MCP_ENABLED=1 for a one-off run.".to_owned(),
        );
    }
    mcp::serve(&store, &settings, &WindowsForegroundProvider.current().name)
}

fn main() {
    let result = match Cli::parse().command {
        Command::Find(args) => find(args),
        Command::Recent { limit } => recent(limit),
        Command::Stats => stats(),
        Command::Pin { clip_id, unpin } => with_store(|store| {
            store.pin(clip_id, !unpin)?;
            println!("clip {clip_id} pinned={}", !unpin);
            Ok(())
        }),
        Command::Rm { clip_id } => with_store(|store| {
            store.delete(clip_id)?;
            println!("clip {clip_id} deleted");
            Ok(())
        }),
        Command::Mcp => serve_mcp(),
    };
    if let Err(error) = result {
        eprintln!("{error}");
        std::process::exit(1);
    }
}

trait Truncate {
    fn if_empty(self, fallback: &str) -> String;
}

impl Truncate for String {
    fn if_empty(self, fallback: &str) -> String {
        if self.trim().is_empty() {
            fallback.to_owned()
        } else {
            self
        }
    }
}

fn truncate(value: &str, max: usize) -> String {
    if value.chars().count() <= max {
        return value.to_owned();
    }
    value
        .chars()
        .take(max.saturating_sub(1))
        .collect::<String>()
        + "…"
}
