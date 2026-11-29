use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, RwLock};
use std::thread;
use std::time::Duration;

use image::RgbaImage;

use crate::models::CapturedClip;
use crate::sanitizer::{is_blocked_app, Sanitizer};
use crate::store::{now_ms, Store};
use crate::Settings;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AppInfo {
    pub name: String,
    pub title: String,
    pub hwnd: isize,
}

pub trait ClipboardReader: Send + Sync {
    fn sequence(&self) -> u32;
    fn read(&self) -> Result<Option<CapturedClip>, String>;
}

pub trait ForegroundProvider: Send + Sync {
    fn current(&self) -> AppInfo;
}

pub trait OcrEngine: Send + Sync {
    fn recognize(&self, image: &RgbaImage) -> Result<String, String>;
}

#[derive(Default)]
pub struct NoopOcrEngine;

impl OcrEngine for NoopOcrEngine {
    fn recognize(&self, _image: &RgbaImage) -> Result<String, String> {
        Ok(String::new())
    }
}

pub struct FakeClipboardReader {
    clips: Mutex<VecDeque<CapturedClip>>,
    sequence: AtomicU32,
}

impl FakeClipboardReader {
    pub fn new(clips: impl IntoIterator<Item = CapturedClip>) -> Self {
        Self {
            clips: Mutex::new(clips.into_iter().collect()),
            sequence: AtomicU32::new(0),
        }
    }
}

impl ClipboardReader for FakeClipboardReader {
    fn sequence(&self) -> u32 {
        self.sequence.load(Ordering::SeqCst).wrapping_add(1)
    }

    fn read(&self) -> Result<Option<CapturedClip>, String> {
        let clip = self.clips.lock().unwrap().pop_front();
        if clip.is_some() {
            self.sequence.fetch_add(1, Ordering::SeqCst);
        }
        Ok(clip)
    }
}

pub struct FakeForegroundProvider {
    apps: Mutex<VecDeque<AppInfo>>,
}

impl FakeForegroundProvider {
    pub fn new(apps: impl IntoIterator<Item = AppInfo>) -> Self {
        Self {
            apps: Mutex::new(apps.into_iter().collect()),
        }
    }
}

impl ForegroundProvider for FakeForegroundProvider {
    fn current(&self) -> AppInfo {
        let mut apps = self.apps.lock().unwrap();
        if apps.len() > 1 {
            apps.pop_front().unwrap_or_default()
        } else {
            apps.front().cloned().unwrap_or_default()
        }
    }
}

#[derive(Clone, Copy)]
pub struct FakeOcrEngine {
    pub text: &'static str,
}

impl OcrEngine for FakeOcrEngine {
    fn recognize(&self, _image: &RgbaImage) -> Result<String, String> {
        Ok(self.text.to_owned())
    }
}

#[derive(Default)]
struct Suppression {
    until: i64,
    text: String,
}

pub struct CaptureService<R, P, O> {
    settings: Arc<RwLock<Settings>>,
    store: Arc<Store>,
    reader: R,
    provenance: P,
    ocr: O,
    last_sequence: AtomicU32,
    suppression: Mutex<Suppression>,
    now: fn() -> i64,
}

impl<R, P, O> CaptureService<R, P, O>
where
    R: ClipboardReader,
    P: ForegroundProvider,
    O: OcrEngine,
{
    pub fn new(
        settings: Arc<RwLock<Settings>>,
        store: Arc<Store>,
        reader: R,
        provenance: P,
        ocr: O,
    ) -> Self {
        let last_sequence = reader.sequence();
        Self {
            settings,
            store,
            reader,
            provenance,
            ocr,
            last_sequence: AtomicU32::new(last_sequence),
            suppression: Mutex::new(Suppression::default()),
            now: now_ms,
        }
    }

    pub fn with_clock(mut self, now: fn() -> i64) -> Self {
        self.now = now;
        self
    }

    pub fn set_last_sequence(&self, sequence: u32) {
        self.last_sequence.store(sequence, Ordering::SeqCst);
    }

    pub fn sync_sequence(&self) {
        self.set_last_sequence(self.reader.sequence());
    }

    pub fn suppress_paste(&self, text: &str) {
        let mut state = self.suppression.lock().unwrap();
        state.until = (self.now)() + 1_200;
        state.text = text.to_owned();
    }

    pub fn poll_once(&self) -> Result<Option<crate::ClipRow>, String> {
        let now = (self.now)();
        let sequence = self.reader.sequence();
        if sequence == self.last_sequence.load(Ordering::SeqCst) {
            return Ok(None);
        }
        self.last_sequence.store(sequence, Ordering::SeqCst);

        let Some(mut captured) = self.reader.read()? else {
            return Ok(None);
        };
        {
            let state = self.suppression.lock().unwrap();
            if now < state.until && captured.text == state.text {
                return Ok(None);
            }
        }

        let app = self.provenance.current();
        let settings = self.settings.read().unwrap().clone();
        if is_excluded(&app.name, &settings.excluded_apps) {
            return Ok(None);
        }

        if captured.kind == "image" && settings.ocr_enabled {
            captured.text = self
                .ocr
                .recognize(captured.image.as_ref().unwrap())
                .unwrap_or_default();
        }

        truncate_text(&mut captured.text, settings.max_text_bytes);
        if captured
            .html
            .as_ref()
            .is_some_and(|html| html.chars().count() > 50_000)
        {
            captured.html = None;
        }
        if captured
            .image
            .as_ref()
            .is_some_and(|image| image.width() as u64 * image.height() as u64 > 40_000_000)
        {
            captured.image = None;
        }

        let sanitizer = Sanitizer::new(settings.excluded_apps.clone(), settings.redact_agent);
        let decision = sanitizer.check(&captured.text, &app.name);
        let blocked = !decision.allowed;
        if blocked {
            captured = CapturedClip {
                kind: captured.kind,
                text: decision.text,
                html: None,
                image: None,
            };
        }

        self.store.add(
            &captured,
            &app.name,
            if settings.store_titles {
                &app.title
            } else {
                ""
            },
            blocked,
            Some(now),
        )
    }

    pub fn run(&self, stop: &AtomicBool, paused: &AtomicBool) {
        while !stop.load(Ordering::SeqCst) {
            let capture_enabled = self.settings.read().unwrap().capture_enabled;
            if capture_enabled && !paused.load(Ordering::SeqCst) {
                let _ = self.poll_once();
            } else {
                self.last_sequence
                    .store(self.reader.sequence(), Ordering::SeqCst);
            }
            let poll = self.settings.read().unwrap().poll_ms.max(50) as u64;
            thread::sleep(Duration::from_millis(poll));
        }
    }
}

fn is_excluded(app_name: &str, excluded_apps: &[String]) -> bool {
    if app_name.is_empty() {
        return false;
    }
    is_blocked_app(app_name)
        || excluded_apps.iter().any(|item| {
            let item = item.to_ascii_lowercase();
            !item.is_empty() && app_name.to_ascii_lowercase().contains(&item)
        })
}

fn truncate_text(text: &mut String, max_bytes: usize) {
    if text.len() > max_bytes {
        let limit = max_bytes / 2;
        let truncated: String = text.chars().take(limit).collect();
        *text = truncated;
    }
}

pub fn html_fragment(raw: &[u8]) -> String {
    let header = &raw[..raw.len().min(4096)];
    let mut values = std::collections::HashMap::new();
    for line in header.split(|byte| *byte == b'\n') {
        let line = String::from_utf8_lossy(line);
        if let Some((key, value)) = line.trim().split_once(':') {
            if let Ok(number) = value.trim().parse::<i64>() {
                values.insert(key.trim().to_owned(), number);
            }
        }
    }
    let Some(start) = values.get("StartFragment").copied() else {
        return String::new();
    };
    let Some(end) = values.get("EndFragment").copied() else {
        return String::new();
    };
    if start < 0 || end <= start || end as usize > raw.len() {
        return String::new();
    }
    String::from_utf8_lossy(&raw[start as usize..end as usize])
        .chars()
        .take(50_000)
        .collect()
}

pub fn wrap_html(fragment: &str) -> Vec<u8> {
    let prefix = "<html><body><!--StartFragment-->";
    let suffix = "<!--EndFragment--></body></html>";
    let body = format!("{prefix}{fragment}{suffix}");
    let head = format!(
        "Version:0.9\r\nStartHTML:{:010}\r\nEndHTML:{:010}\r\nStartFragment:{:010}\r\nEndFragment:{:010}\r\n",
        0, 0, 0, 0
    );
    let start_html = head.len() as i64;
    let end_html = start_html + body.len() as i64;
    let start_fragment = start_html + prefix.len() as i64;
    let end_fragment = start_fragment + fragment.len() as i64;
    format!(
        "Version:0.9\r\nStartHTML:{start_html:010}\r\nEndHTML:{end_html:010}\r\nStartFragment:{start_fragment:010}\r\nEndFragment:{end_fragment:010}\r\n{body}"
    )
    .into_bytes()
}

pub fn dib_bytes(image: &RgbaImage) -> Vec<u8> {
    let (width, height) = image.dimensions();
    let row_size = width as usize * 4;
    let mut output = Vec::with_capacity(40 + row_size * height as usize);
    output.extend_from_slice(&40_u32.to_le_bytes());
    output.extend_from_slice(&(width as i32).to_le_bytes());
    output.extend_from_slice(&(height as i32).to_le_bytes());
    output.extend_from_slice(&1_u16.to_le_bytes());
    output.extend_from_slice(&32_u16.to_le_bytes());
    output.extend_from_slice(&0_u32.to_le_bytes());
    output.extend_from_slice(&((row_size * height as usize) as u32).to_le_bytes());
    output.extend_from_slice(&0_i32.to_le_bytes());
    output.extend_from_slice(&0_i32.to_le_bytes());
    output.extend_from_slice(&0_u32.to_le_bytes());
    output.extend_from_slice(&0_u32.to_le_bytes());
    for y in (0..height as usize).rev() {
        for x in 0..width as usize {
            let pixel = image.get_pixel(x as u32, y as u32).0;
            output.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
        }
    }
    output
}

pub fn image_from_dib(raw: &[u8]) -> Option<RgbaImage> {
    if raw.len() < 40 {
        return None;
    }
    let header_size = u32::from_le_bytes(raw[0..4].try_into().ok()?) as usize;
    if header_size < 40 || raw.len() < header_size {
        return None;
    }
    let width = i32::from_le_bytes(raw[4..8].try_into().ok()?) as i64;
    let raw_height = i32::from_le_bytes(raw[8..12].try_into().ok()?);
    let bits = u16::from_le_bytes(raw[14..16].try_into().ok()?);
    let compression = u32::from_le_bytes(raw[16..20].try_into().ok()?);
    let top_down = raw_height < 0;
    let height = raw_height.unsigned_abs() as i64;
    if width <= 0 || height <= 0 || width > 16_384 || height > 16_384 {
        return None;
    }
    let (width, height) = (width as u32, height as u32);
    let bytes_per_pixel = match bits {
        24 if compression == 0 => 3,
        32 if compression == 0 || compression == 3 => 4,
        _ => return None,
    };
    let data_start = if bits == 32 && compression == 3 {
        header_size.saturating_add(12)
    } else {
        header_size
    };
    let stride = (width as usize * bytes_per_pixel as usize).div_ceil(4) * 4;
    let data = raw.get(data_start..)?;
    let mut image = RgbaImage::new(width, height);
    for y in 0..height as usize {
        let source_y = if top_down { y } else { height as usize - 1 - y };
        let row_start = source_y * stride;
        for x in 0..width as usize {
            let offset = row_start + x * bytes_per_pixel as usize;
            let pixel = match data.get(offset..offset + bytes_per_pixel as usize) {
                Some(values) if bytes_per_pixel == 4 => {
                    image::Rgba([values[2], values[1], values[0], values[3]])
                }
                Some(values) => image::Rgba([values[2], values[1], values[0], 255]),
                None => image::Rgba([0, 0, 0, 0]),
            };
            image.put_pixel(x as u32, y as u32, pixel);
        }
    }
    Some(image)
}
