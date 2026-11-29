pub mod clipboard;
pub mod ocr;
pub mod paste;
pub mod provenance;
pub mod webview2;

pub use clipboard::{WindowsClipboardReader, WindowsClipboardWriter};
pub use ocr::WindowsOcrEngine;
pub use paste::WindowsKeySender;
pub use provenance::{FocusState, WindowsForegroundProvider};

pub const PLATFORM: &str = "windows";
