use std::error::Error;
use std::fs;
use std::time::Instant;

use omoide_core::{CapturedClip, ClipMetadata, Store};

fn main() -> Result<(), Box<dyn Error>> {
    let root = std::env::temp_dir().join(format!("omoide-eval-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let store = Store::open(root.join("eval.sqlite3"), root.join("blobs"))?;
    let now = 1_760_000_000_000_i64;

    let mut clips = Vec::with_capacity(5_000);
    for index in 0..4_976 {
        clips.push((
            CapturedClip::text(
                "text",
                format!("filler prose {index} deploy error invoice timeout CUDA out of memory"),
            ),
            ClipMetadata {
                created_at: Some(now - index as i64),
                source_app: "Terminal".to_owned(),
                ..ClipMetadata::default()
            },
        ));
    }

    let mut needles = Vec::new();
    for index in 0..24 {
        let token = format!("ZQ-{}", 4_812 + index * 37);
        needles.push(token.clone());
        clips.push((
            CapturedClip::text("text", format!("needle {token} deploy error")),
            ClipMetadata {
                created_at: Some(now - index as i64),
                source_app: "VS Code".to_owned(),
                ..ClipMetadata::default()
            },
        ));
    }

    store.add_many(clips)?;

    let mut latencies = Vec::with_capacity(needles.len());
    let mut reciprocal_rank = 0.0;
    let mut recalls = 0;
    for token in &needles {
        let started = Instant::now();
        let hits = store.search(token, 10, "", now, Default::default())?;
        latencies.push(started.elapsed().as_secs_f64() * 1_000.0);
        if let Some(rank) = hits.iter().position(|hit| hit.clip.text.contains(token)) {
            reciprocal_rank += 1.0 / (rank + 1) as f64;
            recalls += 1;
        }
    }

    latencies.sort_by(f64::total_cmp);
    let median = latencies[latencies.len() / 2];
    let queries = needles.len() as f64;
    println!("corpus: 5000 clips");
    println!("queries: {}", needles.len());
    println!("MRR@10: {:.4}", reciprocal_rank / queries);
    println!("Recall@10: {:.4}", recalls as f64 / queries);
    println!("median query latency: {median:.3} ms");
    println!("misses: {}", needles.len() - recalls);

    let _ = fs::remove_dir_all(&root);

    if recalls != needles.len() {
        return Err("ranking regression: at least one needle was missed".into());
    }
    Ok(())
}
