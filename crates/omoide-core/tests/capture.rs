use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::Duration;

use image::RgbaImage;
use omoide_core::capture::{dib_bytes, html_fragment, image_from_dib, wrap_html};
use omoide_core::{
    AppInfo, CaptureService, CapturedClip, FakeClipboardReader, FakeForegroundProvider,
    FakeOcrEngine, Settings, Store,
};

fn root(label: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!(
        "omoide-capture-{label}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

fn clock() -> i64 {
    1_800_000_000_000
}

#[test]
fn capture_pipeline_applies_ocr_exclusions_and_secret_blocking() {
    let dir = root("pipeline");
    let store = Arc::new(Store::open(dir.join("omoide.sqlite3"), dir.join("blobs")).unwrap());
    let settings = Settings {
        excluded_apps: vec!["notepad".to_owned()],
        ..Settings::default()
    };
    let settings = Arc::new(RwLock::new(settings));

    let mut image = RgbaImage::new(2, 2);
    image.put_pixel(0, 0, image::Rgba([255, 255, 255, 255]));
    let mut screenshot = CapturedClip::text("image", "");
    screenshot.image = Some(image);

    let reader = FakeClipboardReader::new([
        CapturedClip::text("text", "normal copy"),
        screenshot,
        CapturedClip::text("text", "from a blocked app"),
        CapturedClip::text("text", "token=abcdefghijklmnop"),
    ]);
    let provenance = FakeForegroundProvider::new([
        AppInfo {
            name: "VS Code".to_owned(),
            title: "main.rs".to_owned(),
            hwnd: 1,
        },
        AppInfo {
            name: "Chrome".to_owned(),
            title: String::new(),
            hwnd: 2,
        },
        AppInfo {
            name: "Notepad".to_owned(),
            title: String::new(),
            hwnd: 3,
        },
        AppInfo {
            name: "PowerShell".to_owned(),
            title: String::new(),
            hwnd: 4,
        },
    ]);
    let service = CaptureService::new(
        settings,
        store.clone(),
        reader,
        provenance,
        FakeOcrEngine {
            text: "button label",
        },
    )
    .with_clock(clock);
    service.set_last_sequence(0);

    let first = service.poll_once().unwrap().unwrap();
    let image_row = service.poll_once().unwrap().unwrap();
    let third = service.poll_once().unwrap();
    let fourth = service.poll_once().unwrap();

    assert_eq!(first.text, "normal copy");
    assert_eq!(image_row.kind, "image");
    assert_eq!(image_row.text, "button label");
    assert!(third.is_none());
    let blocked = fourth.unwrap();
    assert!(blocked.blocked);
    assert_eq!(blocked.text, "[blocked: possible credential]");
    assert_eq!(store.stats().unwrap().total, 3);

    let _ = fs::remove_dir_all(dir);
}

#[test]
fn paste_suppression_ignores_our_own_clipboard_write() {
    let dir = root("suppression");
    let store = Arc::new(Store::open(dir.join("db"), dir.join("blobs")).unwrap());
    let settings = Arc::new(RwLock::new(Settings::default()));
    let reader = FakeClipboardReader::new([CapturedClip::text("text", "pasted")]);
    let service = CaptureService::new(
        settings,
        store,
        reader,
        FakeForegroundProvider::new([]),
        FakeOcrEngine { text: "" },
    )
    .with_clock(clock);
    service.set_last_sequence(0);
    service.suppress_paste("pasted");
    assert!(service.poll_once().unwrap().is_none());
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn background_loop_stops_and_respects_pause() {
    let dir = root("loop");
    let store = Arc::new(Store::open(dir.join("db"), dir.join("blobs")).unwrap());
    let settings = Arc::new(RwLock::new(Settings::default()));
    settings.write().unwrap().poll_ms = 10;
    let reader = FakeClipboardReader::new([]);
    let service = Arc::new(CaptureService::new(
        settings,
        store.clone(),
        reader,
        FakeForegroundProvider::new([]),
        FakeOcrEngine { text: "" },
    ));
    let stop = Arc::new(AtomicBool::new(false));
    let paused = Arc::new(AtomicBool::new(true));
    let worker_stop = stop.clone();
    let worker_paused = paused.clone();
    let worker = thread::spawn(move || service.run(&worker_stop, &worker_paused));
    thread::sleep(Duration::from_millis(40));
    stop.store(true, Ordering::SeqCst);
    worker.join().unwrap();
    assert_eq!(store.stats().unwrap().total, 0);
    let _ = fs::remove_dir_all(dir);
}

#[test]
fn html_and_dib_helpers_round_trip() {
    let fragment = "<b>hello</b>";
    let raw = wrap_html(fragment);
    assert_eq!(html_fragment(&raw), fragment);
    assert_eq!(html_fragment(b"no header here"), "");

    let image = RgbaImage::from_fn(3, 2, |x, y| {
        image::Rgba([x as u8 * 10, y as u8 * 10, 0, 255])
    });
    let bytes = dib_bytes(&image);
    let decoded = image_from_dib(&bytes).unwrap();
    assert_eq!(decoded.dimensions(), image.dimensions());
    assert_eq!(decoded.get_pixel(1, 1), image.get_pixel(1, 1));
}
