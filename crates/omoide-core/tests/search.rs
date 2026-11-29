use std::fs;
use std::sync::atomic::{AtomicU64, Ordering};

use omoide_core::ranking::{score_hit, Weights};
use omoide_core::search::{build_fts_expression, highlight_positions, make_snippet, parse_query};
use omoide_core::{CapturedClip, ClipMetadata, ClipRow, Store};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempRoot {
    path: std::path::PathBuf,
}

impl TempRoot {
    fn new() -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("omoide-search-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp root");
        Self { path }
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn clip_row(id: i64, created_at: i64) -> ClipRow {
    ClipRow {
        id,
        created_at,
        kind: "text".to_owned(),
        text: "deploy timeout".to_owned(),
        html: None,
        blob_hash: None,
        source_app: "Chrome".to_owned(),
        source_title: None,
        char_len: 15,
        paste_count: 0,
        last_pasted_at: None,
        pinned: false,
        blocked: false,
    }
}

fn score(clip: &ClipRow) -> f64 {
    score_hit(
        clip,
        -2.0,
        false,
        "VS Code",
        1_800_000_000_000,
        Weights::default(),
    )
}

#[test]
fn query_parser_understands_filters() {
    let query = parse_query("app:Chrome timeout kind:image since:7d pin:yes");
    assert_eq!(query.text, "timeout");
    assert_eq!(query.apps, vec!["chrome"]);
    assert_eq!(query.kinds, vec!["image"]);
    assert_eq!(query.since_days, Some(7));
    assert!(query.pinned_only);
    assert_eq!(query.terms, vec!["timeout"]);
}

#[test]
fn query_parser_ignores_invalid_filters() {
    let query = parse_query("kind:video since:soon pin:maybe app: timeout");
    assert_eq!(query.text, "app: timeout");
    assert!(query.kinds.is_empty());
    assert_eq!(query.since_days, None);
    assert!(!query.pinned_only);
    assert!(query.apps.is_empty());
    assert_eq!(query.terms, vec!["app", "timeout"]);
}

#[test]
fn fts_expression_quotes_user_input() {
    assert_eq!(
        build_fts_expression("deploy \"error\""),
        Some("\"deploy\"* AND \"error\"*".to_owned())
    );
    assert_eq!(build_fts_expression("   "), None);
}

#[test]
fn snippets_and_highlights_handle_unicode() {
    let text = "日本語 timeout and café timeout";
    let ranges = highlight_positions(text, &["timeout".to_owned()], 100);
    assert_eq!(ranges.len(), 2);
    let snippet = make_snippet(&format!("{text} more words"), &["timeout".to_owned()], 12);
    assert!(snippet.contains('…'));
}

#[test]
fn ranking_respects_every_weight() {
    let now = 1_800_000_000_000;
    let base = clip_row(1, now - 10_000);
    let pinned = ClipRow {
        pinned: true,
        ..base.clone()
    };
    let blocked = ClipRow {
        blocked: true,
        ..base.clone()
    };
    let same_app = clip_row(2, now - 10_000);
    let older = clip_row(3, now - 20 * 24 * 3_600_000);
    let frequent = ClipRow {
        paste_count: 10,
        ..base.clone()
    };

    assert!(score(&pinned) > score(&base));
    assert!(score(&blocked) < score(&base));
    assert!(
        score_hit(&same_app, -2.0, false, "Chrome", now, Weights::default()) > score(&same_app)
    );
    assert!(score(&base) > score(&older));
    assert!(score(&frequent) > score(&base));
    assert!(score_hit(&base, -2.0, true, "VS Code", now, Weights::default()) > score(&base));
}

#[test]
fn search_combines_filters_without_breaking_malformed_input() {
    let root = TempRoot::new();
    let store = Store::open(root.path.join("search.sqlite3"), root.path.join("blobs")).unwrap();
    let now = 1_800_000_000_000;
    store
        .add_many([
            (
                CapturedClip::text("text", "timeout in chrome"),
                ClipMetadata {
                    created_at: Some(now - 1_000),
                    source_app: "Chrome".to_owned(),
                    ..ClipMetadata::default()
                },
            ),
            (
                CapturedClip::text("text", "timeout in terminal"),
                ClipMetadata {
                    created_at: Some(now - 2_000),
                    source_app: "Terminal".to_owned(),
                    ..ClipMetadata::default()
                },
            ),
            (
                CapturedClip::text("image", "timeout screenshot"),
                ClipMetadata {
                    created_at: Some(now - 3_000),
                    source_app: "Explorer".to_owned(),
                    ..ClipMetadata::default()
                },
            ),
            (
                CapturedClip::text("text", "timeout old clip"),
                ClipMetadata {
                    created_at: Some(now - 30 * 86_400_000),
                    source_app: "Chrome".to_owned(),
                    ..ClipMetadata::default()
                },
            ),
        ])
        .unwrap();
    for item in store.recent(10).unwrap() {
        if item.kind == "image" {
            store.pin(item.id, true).unwrap();
        }
    }

    assert_eq!(
        store
            .search("app:chrome timeout", 10, "", now, Default::default())
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        store
            .search("kind:image timeout", 10, "", now, Default::default())
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        store
            .search("pin:yes timeout", 10, "", now, Default::default())
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        store
            .search("since:7d timeout", 10, "", now, Default::default())
            .unwrap()
            .len(),
        3
    );
    assert!(!store
        .search("\"\"\" timeout", 10, "", now, Default::default())
        .unwrap()
        .is_empty());
}
