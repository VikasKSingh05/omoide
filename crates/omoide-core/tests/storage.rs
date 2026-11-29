use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use image::RgbaImage;
use omoide_core::{
    data_dir, CapturedClip, ClipMetadata, ClipRow, Sanitizer, SearchHit, Settings, Store,
};
use rusqlite::{params, Connection};
use sha2::{Digest, Sha256};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempRoot {
    path: PathBuf,
}

impl TempRoot {
    fn new(label: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("omoide-core-{label}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp root");
        Self { path }
    }

    fn join(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TempRoot {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn store(root: &TempRoot) -> Store {
    Store::open(root.join("omoide.sqlite3"), root.join("blobs")).expect("open store")
}

#[test]
fn schema_contains_expected_tables() {
    let root = TempRoot::new("schema");
    let store = store(&root);
    let found = store.object_names().unwrap();
    for table in [
        "app_pastes",
        "clips",
        "clips_ai",
        "clips_ad",
        "clips_au",
        "clips_fts",
        "clips_fts_data",
        "clips_tri",
        "clips_tri_data",
        "settings",
    ] {
        assert!(found.iter().any(|name| name == table), "missing {table}");
    }
}

#[test]
fn word_and_substring_indexes_stay_in_sync() {
    let root = TempRoot::new("indexes");
    let store = store(&root);
    let clip = CapturedClip::text("text", "invoice ZQ-4812 deploy timeout");
    let row = store
        .add(&clip, "Terminal", "", false, Some(1_700_000_000_000))
        .expect("add clip")
        .expect("inserted");
    assert_eq!(row.char_len, 30);

    assert_eq!(
        store
            .search("invoice", 10, "", 1_700_000_000_000, Default::default())
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        store
            .search("4812", 10, "", 1_700_000_000_000, Default::default())
            .unwrap()
            .len(),
        1
    );

    store.delete(row.id).expect("delete");
    assert!(store
        .search("invoice", 10, "", 1_700_000_000_000, Default::default())
        .unwrap()
        .is_empty());
    assert!(store
        .search("4812", 10, "", 1_700_000_000_000, Default::default())
        .unwrap()
        .is_empty());
}

#[test]
fn duplicate_content_is_suppressed() {
    let root = TempRoot::new("dedupe");
    let store = store(&root);
    let clip = CapturedClip::text("text", "same content");
    assert!(store
        .add(&clip, "Chrome", "", false, None)
        .unwrap()
        .is_some());
    assert!(store
        .add(&clip, "Chrome", "", false, None)
        .unwrap()
        .is_none());
    assert_eq!(store.stats().unwrap().total, 1);
}

#[test]
fn settings_round_trip_and_malformed_fallback() {
    let root = TempRoot::new("settings");
    let path = root.join("settings.json");
    let mut settings = Settings::default();
    settings
        .update(&serde_json::json!({
            "theme": "light",
            "onboarded": true,
            "excluded_apps": ["Notepad"],
            "retention_days": 30,
            "unknown": 5,
        }))
        .unwrap();
    settings.save_to(&path).unwrap();
    let loaded = Settings::load_from(&path);
    assert_eq!(loaded.theme, "light");
    assert!(loaded.onboarded);
    assert_eq!(loaded.excluded_apps, vec!["Notepad"]);
    assert_eq!(loaded.retention_days, 30);

    fs::write(&path, "{ not json").unwrap();
    assert_eq!(Settings::load_from(&path), Settings::default());
}

#[test]
fn data_dir_prefers_omoide_home() {
    let root = TempRoot::new("data-dir");
    let previous = std::env::var_os("OMOIDE_HOME");
    std::env::set_var("OMOIDE_HOME", root.path.as_os_str());
    let resolved = data_dir();
    match previous {
        Some(value) => std::env::set_var("OMOIDE_HOME", value),
        None => std::env::remove_var("OMOIDE_HOME"),
    }
    assert_eq!(resolved, root.path);
}

#[test]
fn image_blobs_are_stored_and_collected() {
    let root = TempRoot::new("blobs");
    let store = store(&root);
    let mut pixels = Vec::with_capacity(16);
    for _ in 0..4 {
        pixels.extend_from_slice(&[255u8, 0, 0, 255]);
    }
    let image = RgbaImage::from_raw(2, 2, pixels).expect("image");
    let mut clip = CapturedClip::text("image", "red square");
    clip.image = Some(image);
    let row = store
        .add(&clip, "Explorer", "", false, Some(100))
        .unwrap()
        .unwrap();
    let digest = row.blob_hash.expect("digest");
    let blob = root
        .join("blobs")
        .join(&digest[..2])
        .join(format!("{digest}.png"));
    assert!(blob.exists());
    assert!(store
        .blob_data_url(Some(&digest))
        .starts_with("data:image/png;base64,"));

    store.delete(row.id).unwrap();
    assert_eq!(store.gc_blobs().unwrap(), 1);
    assert!(!blob.exists());
}

#[test]
fn retention_delete_uses_cutoff_and_cleans_blobs() {
    let root = TempRoot::new("retention");
    let store = store(&root);
    store
        .add(
            &CapturedClip::text("text", "old clip"),
            "Terminal",
            "",
            false,
            Some(100),
        )
        .unwrap();
    store
        .add(
            &CapturedClip::text("text", "new clip"),
            "Terminal",
            "",
            false,
            Some(200_000_000_000),
        )
        .unwrap();
    assert_eq!(store.cleanup_with_now(1, 200_000_000_000).unwrap(), 1);
    assert_eq!(store.stats().unwrap().total, 1);
}

#[test]
fn metadata_add_many_and_paste_counts() {
    let root = TempRoot::new("metadata");
    let store = store(&root);
    let inserted = store
        .add_many([
            (
                CapturedClip::text("text", "one"),
                ClipMetadata {
                    created_at: Some(100),
                    source_app: "VS Code".to_owned(),
                    ..ClipMetadata::default()
                },
            ),
            (
                CapturedClip::text("text", "two"),
                ClipMetadata {
                    created_at: Some(200),
                    source_app: "Chrome".to_owned(),
                    blocked: true,
                    ..ClipMetadata::default()
                },
            ),
            (CapturedClip::text("text", "one"), ClipMetadata::default()),
        ])
        .unwrap();
    assert_eq!(inserted, 2);
    let row = store.recent(1).unwrap().remove(0);
    assert_eq!(row.source_app, "Chrome");
    assert!(row.blocked);
    store.record_paste(row.id).unwrap();
    let updated = store.get(row.id).unwrap().unwrap();
    assert_eq!(updated.paste_count, 1);
    assert!(updated.last_pasted_at.is_some());

    let conn = Connection::open(root.join("omoide.sqlite3")).unwrap();
    let count: i64 = conn
        .query_row(
            "SELECT count FROM app_pastes WHERE app = ?1",
            params!["Chrome"],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(count, 1);
}

#[test]
fn sanitizer_blocks_secrets_and_password_managers() {
    let sanitizer = Sanitizer::default();
    assert!(sanitizer.check("token=abcdefghijklmnop", "Chrome").blocked);
    assert!(sanitizer.check("hello", "1Password").blocked);
    let redacted = sanitizer.redact("key sk-abcdefghijklmnopqrstuvwxyz end");
    assert_eq!(redacted, "key [redacted] end");
}

#[test]
fn blob_path_uses_sha_prefix() {
    let path = omoide_core::store::blob_path("blobs", "abcdef123456");
    assert_eq!(path, Path::new("blobs").join("ab").join("abcdef123456.png"));
}

#[test]
fn image_content_hash_matches_pillow_rgb_bytes() {
    let rgb = [255u8, 0, 0, 255, 0, 0, 255, 0, 0, 255, 0, 0];
    let mut pixels = Vec::with_capacity(16);
    for pixel in rgb.as_chunks::<3>().0 {
        pixels.extend_from_slice(&[pixel[0], pixel[1], pixel[2], 255]);
    }
    let image = RgbaImage::from_raw(2, 2, pixels).expect("image");
    let mut clip = CapturedClip::text("image", "red square");
    clip.image = Some(image);

    let mut expected = Sha256::new();
    expected.update(b"red square");
    expected.update(b"\0image\0");
    expected.update(rgb);
    assert_eq!(clip.content_hash(), format!("{:x}", expected.finalize()));
}

#[test]
fn serialized_rows_match_v1_contract() {
    let clip = ClipRow {
        id: 1,
        created_at: 100,
        kind: "text".to_owned(),
        text: "hello".to_owned(),
        html: Some("<b>hello</b>".to_owned()),
        blob_hash: None,
        source_app: "Chrome".to_owned(),
        source_title: None,
        char_len: 5,
        paste_count: 0,
        last_pasted_at: None,
        pinned: false,
        blocked: false,
    };
    let value = serde_json::to_value(&clip).unwrap();
    assert!(value.get("html").is_none());
    assert!(value.get("blob_hash").unwrap().is_null());
    assert_eq!(value["source_title"], "");
    assert!(value.get("last_pasted_at").unwrap().is_null());

    let hit = SearchHit {
        clip,
        score: 0.123_456,
        terms: vec!["hello".to_owned()],
        snippet: "hello".to_owned(),
    };
    let value = serde_json::to_value(&hit).unwrap();
    assert_eq!(value["score"], 0.1235);
    assert_eq!(value["terms"], serde_json::json!(["hello"]));
    assert_eq!(value["snippet"], "hello");
}
