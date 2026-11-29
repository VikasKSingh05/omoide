use std::error::Error;
use std::fs;
use std::time::Instant;

use omoide_core::store::now_ms;
use omoide_core::{CapturedClip, ClipMetadata, Store};

const COUNT: usize = 100_000;
const QUERIES: &[&str] = &[
    "timeout",
    "invoice",
    "99381",
    "deploy error",
    "chrome",
    "CUDA out of memory",
    "https://example.com",
    "last week",
];

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }

    fn below(&mut self, max: u64) -> u64 {
        self.next() % max
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let root = std::env::temp_dir().join(format!("omoide-bench-rust-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let db_path = root.join("bench.sqlite3");
    let store = Store::open(&db_path, root.join("blobs"))?;
    let now = now_ms();
    let apps = ["Chrome", "Terminal", "VS Code", "Mail", "Slack"];
    let mut rng = Rng(7);

    let clips = (0..COUNT).map(|index| {
        let text = match index % 5 {
            0 => format!(
                "invoice {index} amount {}.23 paid by vendor{}",
                index * 7,
                index % 100
            ),
            1 => format!(
                "deploy timeout ref {index} in service-{} at 03:{}",
                index % 50,
                index % 60
            ),
            2 => format!(
                "CUDA out of memory on gpu{} during batch {index}",
                index % 8
            ),
            3 => format!("see https://example.com/ticket/{index} for the full thread"),
            _ => format!("the quick brown fox {index} jumped over the lazy dog"),
        };
        (
            CapturedClip::text("text", text),
            ClipMetadata {
                created_at: Some(now - rng.below(90 * 86_400_000) as i64),
                source_app: apps[index % apps.len()].to_owned(),
                ..ClipMetadata::default()
            },
        )
    });

    let started = Instant::now();
    store.add_many(clips)?;
    println!(
        "indexed {COUNT} clips in {:.1} s",
        started.elapsed().as_secs_f64()
    );

    store.checkpoint()?;
    let size = fs::metadata(&db_path)?.len();
    println!(
        "database size: {:.1} MB ({:.0} B/clip)",
        size as f64 / 1_000_000.0,
        size as f64 / COUNT as f64
    );

    for query in QUERIES {
        store.search(query, 20, "", now, Default::default())?;
        let mut samples = Vec::with_capacity(20);
        let mut hits = 0;
        for _ in 0..20 {
            let started = Instant::now();
            hits = store.search(query, 20, "", now, Default::default())?.len();
            samples.push(started.elapsed().as_secs_f64() * 1_000.0);
        }
        samples.sort_by(f64::total_cmp);
        let median = samples[samples.len() / 2];
        let p95 = samples[(samples.len() as f64 * 0.95) as usize - 1];
        println!(
            "{:<28} median {:6.2} ms  p95 {:6.2} ms  hits {hits}",
            format!("{query:?}"),
            median,
            p95
        );
    }
    println!("stats: {:?}", store.stats()?);

    let _ = fs::remove_dir_all(&root);
    Ok(())
}
