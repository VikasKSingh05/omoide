use std::env;
use std::fs;
use std::path::PathBuf;

use crate::{CapturedClip, Store};

pub fn requested() -> bool {
    let trigger = std::env::current_exe()
        .ok()
        .and_then(|path| path.parent().map(PathBuf::from))
        .map(|parent| parent.join("omoide-selftest.trigger").exists())
        .unwrap_or(false);
    std::env::args().any(|arg| arg == "--selftest")
        || env::var_os("OMOIDE_SELFTEST").is_some_and(|value| value == std::ffi::OsStr::new("1"))
        || trigger
}

pub fn run() -> i32 {
    let output = env::var_os("OMOIDE_SELFTEST_OUT");
    match check() {
        Ok(message) => {
            if let Some(path) = output {
                let _ = fs::write(path, format!("{message}\n"));
            }
            0
        }
        Err(error) => {
            let message = format!("selftest failed: {error}");
            if let Some(path) = output {
                let _ = fs::write(path, format!("{message}\n"));
            }
            eprintln!("{message}");
            1
        }
    }
}

fn check() -> Result<String, String> {
    let root = env::temp_dir().join(format!("omoide-selftest-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let store = Store::open(root.join("selftest.sqlite3"), root.join("blobs"))?;
    let clip = store
        .add(
            &CapturedClip::text("text", "selftest deploy timeout"),
            "Terminal",
            "",
            false,
            None,
        )?
        .ok_or("store.add returned None")?;
    let hits = store.search(
        "deploy timeout",
        10,
        "",
        crate::store::now_ms(),
        Default::default(),
    )?;
    let stats = store.stats()?;
    let result = if hits.first().is_some_and(|hit| hit.clip.id == clip.id) && stats.total == 1 {
        Ok(format!(
            "ok: clip {}, {} hit(s), {} stored",
            clip.id,
            hits.len(),
            stats.total
        ))
    } else {
        Err(format!("unexpected result: {hits:?} {stats:?}"))
    };
    drop(store);
    let _ = fs::remove_dir_all(&root);
    result
}
