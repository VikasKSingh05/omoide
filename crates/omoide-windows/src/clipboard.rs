use std::ptr;
use std::thread;
use std::time::Duration;

use image::RgbaImage;
use omoide_core::capture::{dib_bytes, html_fragment, image_from_dib, wrap_html};
use omoide_core::{CapturedClip, ClipboardReader, ClipboardWriter};
use windows::core::{HSTRING, PWSTR};
use windows::Win32::Foundation::{HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
    GetClipboardSequenceNumber, OpenClipboard, RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::System::Ole::{CF_DIB, CF_UNICODETEXT};

#[derive(Default)]
pub struct WindowsClipboardReader;

impl ClipboardReader for WindowsClipboardReader {
    fn sequence(&self) -> u32 {
        unsafe { GetClipboardSequenceNumber() }
    }

    fn read(&self) -> Result<Option<CapturedClip>, String> {
        with_clipboard(|| {
            let mut formats = Vec::new();
            let mut format = 0_u32;
            loop {
                let next = unsafe { EnumClipboardFormats(format) };
                if next == 0 {
                    break;
                }
                formats.push(next);
                format = next;
            }

            let mut text = String::new();
            if formats.contains(&(CF_UNICODETEXT.0 as u32)) {
                let handle = unsafe { GetClipboardData(CF_UNICODETEXT.0 as u32) }
                    .map_err(|error| error.to_string())?;
                text = read_global_string(handle)?;
            }

            let mut html = None;
            let html_format = unsafe { RegisterClipboardFormatW(&HSTRING::from("HTML Format")) };
            if formats.contains(&html_format) {
                if let Ok(handle) = unsafe { GetClipboardData(html_format) } {
                    html = read_global_bytes(handle).ok().and_then(|raw| {
                        let value = html_fragment(&raw);
                        (!value.trim().is_empty()).then_some(value)
                    });
                }
            }

            if !text.trim().is_empty()
                || html
                    .as_deref()
                    .is_some_and(|value| !value.trim().is_empty())
            {
                return Ok(Some(CapturedClip {
                    kind: if html.is_some() { "html" } else { "text" }.to_owned(),
                    text,
                    html,
                    image: None,
                }));
            }

            if formats.contains(&(CF_DIB.0 as u32)) {
                let handle = unsafe { GetClipboardData(CF_DIB.0 as u32) }
                    .map_err(|error| error.to_string())?;
                let raw = read_global_bytes(handle)?;
                if let Some(image) = image_from_dib(&raw) {
                    return Ok(Some(CapturedClip {
                        kind: "image".to_owned(),
                        text: String::new(),
                        html: None,
                        image: Some(image),
                    }));
                }
            }
            Ok(None)
        })
    }
}

#[derive(Default)]
pub struct WindowsClipboardWriter;

impl ClipboardWriter for WindowsClipboardWriter {
    fn write_text(&self, text: &str, html: Option<&str>) -> Result<(), String> {
        with_clipboard(|| {
            unsafe { EmptyClipboard() }.map_err(|error| error.to_string())?;
            let wide = HSTRING::from(text);
            let mut units = wide.to_vec();
            units.push(0);
            set_global_data(CF_UNICODETEXT.0 as u32, bytemuck_cast(&units))?;
            if let Some(fragment) = html.filter(|value| !value.is_empty()) {
                let format = unsafe { RegisterClipboardFormatW(&HSTRING::from("HTML Format")) };
                let raw = wrap_html(fragment);
                set_global_data(format, &raw)?;
            }
            Ok(())
        })
    }

    fn write_image(&self, image: &RgbaImage) -> Result<(), String> {
        with_clipboard(|| {
            unsafe { EmptyClipboard() }.map_err(|error| error.to_string())?;
            let raw = dib_bytes(image);
            set_global_data(CF_DIB.0 as u32, &raw)
        })
    }
}

fn bytemuck_cast(units: &[u16]) -> &[u8] {
    unsafe { std::slice::from_raw_parts(units.as_ptr() as *const u8, units.len() * 2) }
}

fn with_clipboard<T>(action: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    for _ in 0..10 {
        unsafe {
            if OpenClipboard(None).is_ok() {
                let result = action();
                let _ = CloseClipboard();
                return result;
            }
        }
        thread::sleep(Duration::from_millis(20));
    }
    Err("could not open the clipboard".to_owned())
}

fn read_global_string(handle: HANDLE) -> Result<String, String> {
    let global = HGLOBAL(handle.0);
    unsafe {
        let pointer = GlobalLock(global);
        if pointer.is_null() {
            return Err("could not lock clipboard text".to_owned());
        }
        let result = PWSTR(pointer as *mut u16)
            .to_string()
            .map_err(|error| error.to_string());
        let _ = GlobalUnlock(global);
        result
    }
}

fn read_global_bytes(handle: HANDLE) -> Result<Vec<u8>, String> {
    let global = HGLOBAL(handle.0);
    unsafe {
        let pointer = GlobalLock(global);
        if pointer.is_null() {
            return Err("could not lock clipboard data".to_owned());
        }
        let size = GlobalSize(global);
        let bytes = std::slice::from_raw_parts(pointer as *const u8, size).to_vec();
        let _ = GlobalUnlock(global);
        Ok(bytes)
    }
}

fn set_global_data(format: u32, bytes: &[u8]) -> Result<(), String> {
    unsafe {
        let handle = GlobalAlloc(GMEM_MOVEABLE, bytes.len()).map_err(|error| error.to_string())?;
        let pointer = GlobalLock(handle);
        if pointer.is_null() {
            let _ = windows::Win32::Foundation::GlobalFree(Some(handle));
            return Err("could not lock clipboard memory".to_owned());
        }
        ptr::copy_nonoverlapping(bytes.as_ptr(), pointer as *mut u8, bytes.len());
        let _ = GlobalUnlock(handle);
        if SetClipboardData(format, Some(HANDLE(handle.0))).is_err() {
            let _ = windows::Win32::Foundation::GlobalFree(Some(handle));
            return Err("could not set clipboard data".to_owned());
        }
    }
    Ok(())
}
