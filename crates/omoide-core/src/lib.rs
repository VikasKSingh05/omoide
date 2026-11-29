pub mod config;
pub mod models;
pub mod ranking;
pub mod sanitizer;
pub mod search;
pub mod store;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub use config::{data_dir, Settings};
pub use models::{CapturedClip, ClipRow, SearchHit, Stats};
pub use sanitizer::{Decision, Sanitizer};
pub use store::{ClipMetadata, Store};
