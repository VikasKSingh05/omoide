use std::path::{Path, PathBuf};

use image::RgbaImage;

use crate::models::ClipRow;
use crate::store::blob_path;

pub trait ClipboardWriter: Send + Sync {
    fn write_text(&self, text: &str, html: Option<&str>) -> Result<(), String>;
    fn write_image(&self, image: &RgbaImage) -> Result<(), String>;
}

pub trait KeySender: Send + Sync {
    fn send_paste(&self) -> Result<(), String>;
}

pub trait FocusRestorer: Send + Sync {
    fn restore(&self, hwnd: isize);
}

pub struct PasteController<W, K, F> {
    writer: W,
    keys: K,
    focus: F,
    blobs_dir: PathBuf,
}

impl<W, K, F> PasteController<W, K, F>
where
    W: ClipboardWriter,
    K: KeySender,
    F: FocusRestorer,
{
    pub fn new(writer: W, keys: K, focus: F, blobs_dir: impl AsRef<Path>) -> Self {
        Self {
            writer,
            keys,
            focus,
            blobs_dir: blobs_dir.as_ref().to_path_buf(),
        }
    }

    pub fn apply(&self, clip: &ClipRow) -> Result<(), String> {
        if clip.kind == "image" {
            if let Some(digest) = clip.blob_hash.as_deref() {
                if let Ok(data) = std::fs::read(blob_path(&self.blobs_dir, digest)) {
                    if let Ok(image) =
                        image::load_from_memory_with_format(&data, image::ImageFormat::Png)
                    {
                        return self.writer.write_image(&image.to_rgba8());
                    }
                }
            }
        }
        self.writer.write_text(&clip.text, clip.html.as_deref())
    }

    pub fn paste(&self, clip: &ClipRow, previous_hwnd: isize) -> Result<(), String> {
        self.apply(clip)?;
        self.focus.restore(previous_hwnd);
        self.keys.send_paste()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    use super::*;

    struct RecordingWriter {
        text: Arc<std::sync::Mutex<Option<String>>>,
    }

    impl ClipboardWriter for RecordingWriter {
        fn write_text(&self, text: &str, _html: Option<&str>) -> Result<(), String> {
            *self.text.lock().unwrap() = Some(text.to_owned());
            Ok(())
        }

        fn write_image(&self, image: &RgbaImage) -> Result<(), String> {
            *self.text.lock().unwrap() =
                Some(format!("image {}x{}", image.width(), image.height()));
            Ok(())
        }
    }

    struct CountingKeys {
        count: Arc<AtomicUsize>,
    }

    impl KeySender for CountingKeys {
        fn send_paste(&self) -> Result<(), String> {
            self.count.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    struct RecordingFocus {
        hwnd: Arc<std::sync::Mutex<isize>>,
    }

    impl FocusRestorer for RecordingFocus {
        fn restore(&self, hwnd: isize) {
            *self.hwnd.lock().unwrap() = hwnd;
        }
    }

    #[test]
    fn paste_writes_restores_focus_and_sends_keys() {
        let text = Arc::new(std::sync::Mutex::new(None));
        let count = Arc::new(AtomicUsize::new(0));
        let hwnd = Arc::new(std::sync::Mutex::new(0));
        let controller = PasteController::new(
            RecordingWriter { text: text.clone() },
            CountingKeys {
                count: count.clone(),
            },
            RecordingFocus { hwnd: hwnd.clone() },
            "blobs",
        );
        let clip = ClipRow {
            id: 1,
            created_at: 0,
            kind: "text".to_owned(),
            text: "hello".to_owned(),
            html: None,
            blob_hash: None,
            source_app: String::new(),
            source_title: None,
            char_len: 5,
            paste_count: 0,
            last_pasted_at: None,
            pinned: false,
            blocked: false,
        };

        controller.paste(&clip, 42).unwrap();
        assert_eq!(*text.lock().unwrap(), Some("hello".to_owned()));
        assert_eq!(count.load(Ordering::SeqCst), 1);
        assert_eq!(*hwnd.lock().unwrap(), 42);
    }
}
