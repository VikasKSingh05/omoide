pub mod capture;
pub mod config;
pub mod mcp;
pub mod models;
pub mod paste;
pub mod ranking;
pub mod sanitizer;
pub mod search;
pub mod selftest;
pub mod store;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub use capture::{
    AppInfo, CaptureService, ClipboardReader, FakeClipboardReader, FakeForegroundProvider,
    FakeOcrEngine, ForegroundProvider, NoopOcrEngine, OcrEngine,
};
pub use config::{data_dir, Settings};
pub use models::{CapturedClip, ClipRow, SearchHit, Stats};
pub use paste::{ClipboardWriter, FocusRestorer, KeySender, PasteController};
pub use sanitizer::{Decision, Sanitizer};
pub use store::{ClipMetadata, Store};
