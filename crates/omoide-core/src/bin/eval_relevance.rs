use std::collections::{HashMap, HashSet};
use std::error::Error;
use std::fs;
use std::time::Instant;

use omoide_core::{CapturedClip, ClipMetadata, Store};
use serde::Deserialize;

#[derive(Deserialize)]
struct Dataset {
    name: String,
    #[serde(default)]
    kind: String,
    #[serde(default)]
    description: String,
    distractor_count: usize,
    distractor_template: String,
    distractor_source_app: String,
    clips: Vec<LabelledClip>,
    queries: Vec<LabelledQuery>,
}

#[derive(Deserialize)]
struct LabelledClip {
    label: String,
    text: String,
    #[serde(default)]
    source_app: String,
    #[serde(default)]
    created_at_offset_ms: i64,
}

#[derive(Deserialize)]
struct LabelledQuery {
    query: String,
    relevant: Vec<String>,
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dataset_path = args.iter().find(|arg| !arg.starts_with("--"));
    let raw = match dataset_path {
        Some(path) => fs::read_to_string(path)?,
        None => include_str!("../../data/relevance.json").to_owned(),
    };
    let dataset: Dataset = serde_json::from_str(&raw)?;
    let allow_misses = args.iter().any(|arg| arg == "--allow-misses");

    let root = std::env::temp_dir().join(format!("omoide-relevance-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let store = Store::open(root.join("relevance.sqlite3"), root.join("blobs"))?;
    let now = 1_760_000_000_000_i64;

    let distractors = (0..dataset.distractor_count).map(|index| {
        (
            CapturedClip::text(
                "text",
                dataset
                    .distractor_template
                    .replace("{index}", &index.to_string()),
            ),
            ClipMetadata {
                created_at: Some(now - index as i64),
                source_app: dataset.distractor_source_app.clone(),
                ..ClipMetadata::default()
            },
        )
    });
    store.add_many(distractors)?;

    let mut labels = HashMap::new();
    for clip in &dataset.clips {
        let source_app = if clip.source_app.is_empty() {
            "VS Code"
        } else {
            &clip.source_app
        };
        let Some(row) = store.add(
            &CapturedClip::text("text", &clip.text),
            source_app,
            "",
            false,
            Some(now.saturating_sub(clip.created_at_offset_ms)),
        )?
        else {
            return Err(format!("labelled clip was not stored: {}", clip.label).into());
        };
        labels.insert(clip.label.clone(), row.id);
    }

    let corpus_size = dataset.distractor_count + dataset.clips.len();
    let mut latencies = Vec::with_capacity(dataset.queries.len());
    let mut reciprocal_rank = 0.0;
    let mut recalls = 0;
    let mut misses = Vec::new();
    for query in &dataset.queries {
        let relevant: HashSet<i64> = query
            .relevant
            .iter()
            .map(|label| {
                labels
                    .get(label)
                    .copied()
                    .ok_or_else(|| format!("query references unknown label: {label}"))
            })
            .collect::<Result<_, _>>()?;
        if relevant.is_empty() {
            return Err(format!("query has no relevant labels: {}", query.query).into());
        }

        let started = Instant::now();
        let hits = store.search(&query.query, 10, "", now, Default::default())?;
        latencies.push(started.elapsed().as_secs_f64() * 1_000.0);
        if let Some(rank) = hits.iter().position(|hit| relevant.contains(&hit.clip.id)) {
            reciprocal_rank += 1.0 / (rank + 1) as f64;
            recalls += 1;
        } else {
            misses.push(query.query.clone());
        }
    }

    latencies.sort_by(f64::total_cmp);
    let median = latencies
        .get(latencies.len() / 2)
        .copied()
        .unwrap_or_default();
    let queries = dataset.queries.len() as f64;
    let label_kind = if dataset.kind.is_empty() {
        "unspecified"
    } else {
        &dataset.kind
    };

    println!("dataset: {}", dataset.name);
    println!("labels: {label_kind}");
    if !dataset.description.is_empty() {
        println!("note: {}", dataset.description);
    }
    println!("corpus: {corpus_size} clips");
    println!("queries: {}", dataset.queries.len());
    println!("MRR@10: {:.4}", reciprocal_rank / queries);
    println!("Recall@10: {:.4}", recalls as f64 / queries);
    println!("median query latency: {median:.3} ms");
    println!("misses: {}", misses.len());
    for miss in &misses {
        println!("miss: {miss}");
    }

    let _ = fs::remove_dir_all(&root);

    if !allow_misses && !misses.is_empty() {
        return Err("relevance regression: at least one labelled query was missed".into());
    }
    Ok(())
}
