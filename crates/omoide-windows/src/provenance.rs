use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::Path;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::Mutex;

use omoide_core::{AppInfo, FocusRestorer, ForegroundProvider};
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId, SetForegroundWindow, ShowWindow,
    SW_RESTORE,
};

const FRIENDLY_NAMES: &[(&str, &str)] = &[
    ("chrome.exe", "Chrome"),
    ("msedge.exe", "Edge"),
    ("firefox.exe", "Firefox"),
    ("code.exe", "VS Code"),
    ("windowsterminal.exe", "Terminal"),
    ("windows-terminal.exe", "Terminal"),
    ("cmd.exe", "Command Prompt"),
    ("powershell.exe", "PowerShell"),
    ("pwsh.exe", "PowerShell"),
    ("explorer.exe", "Explorer"),
    ("notepad.exe", "Notepad"),
    ("outlook.exe", "Outlook"),
    ("winword.exe", "Word"),
    ("excel.exe", "Excel"),
    ("slack.exe", "Slack"),
    ("discord.exe", "Discord"),
    ("telegram.exe", "Telegram"),
    ("whatsapp.exe", "WhatsApp"),
    ("obsidian.exe", "Obsidian"),
    ("devenv.exe", "Visual Studio"),
    ("python.exe", "Python"),
];

pub struct WindowsForegroundProvider;

impl ForegroundProvider for WindowsForegroundProvider {
    fn current(&self) -> AppInfo {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() {
                return AppInfo::default();
            }
            let mut pid = 0_u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                return AppInfo::default();
            };
            let mut buffer = vec![0_u16; 1024];
            let mut length = buffer.len() as u32;
            let image = QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                windows::core::PWSTR(buffer.as_mut_ptr()),
                &mut length,
            )
            .ok()
            .map(|_| {
                OsString::from_wide(&buffer[..length as usize])
                    .to_string_lossy()
                    .into_owned()
            })
            .unwrap_or_default();
            let _ = CloseHandle(process);

            let exe = Path::new(&image)
                .file_name()
                .map(|name| name.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            let name = FRIENDLY_NAMES
                .iter()
                .find(|(candidate, _)| *candidate == exe)
                .map(|(_, friendly)| (*friendly).to_owned())
                .unwrap_or_else(|| {
                    let stem = Path::new(&exe)
                        .file_stem()
                        .map(|stem| stem.to_string_lossy().replace('_', " "))
                        .unwrap_or_default();
                    stem.split_whitespace()
                        .map(|word| {
                            let mut chars = word.chars();
                            match chars.next() {
                                Some(first) => {
                                    first.to_uppercase().collect::<String>() + chars.as_str()
                                }
                                None => String::new(),
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(" ")
                });
            let mut title_buffer = [0_u16; 512];
            let count = GetWindowTextW(hwnd, &mut title_buffer);
            let title = if count > 0 {
                OsString::from_wide(&title_buffer[..count as usize])
                    .to_string_lossy()
                    .replace(['\r', '\n', '\t'], " ")
                    .chars()
                    .take(120)
                    .collect::<String>()
                    .trim()
                    .to_owned()
            } else {
                String::new()
            };

            AppInfo {
                name,
                title,
                hwnd: hwnd.0 as isize,
            }
        }
    }
}

#[derive(Default)]
pub struct FocusState {
    previous_hwnd: AtomicIsize,
    previous_app: Mutex<String>,
}

impl FocusState {
    pub fn remember(&self, app_name: &str) {
        unsafe {
            let hwnd = GetForegroundWindow();
            self.previous_hwnd.store(hwnd.0 as isize, Ordering::SeqCst);
        }
        *self.previous_app.lock().unwrap() = app_name.to_owned();
    }

    pub fn take(&self) -> isize {
        self.previous_hwnd.swap(0, Ordering::SeqCst)
    }

    pub fn previous_app(&self) -> String {
        self.previous_app.lock().unwrap().clone()
    }
}

impl FocusRestorer for FocusState {
    fn restore(&self, hwnd: isize) {
        if hwnd == 0 {
            return;
        }
        unsafe {
            let hwnd = HWND(hwnd as *mut core::ffi::c_void);
            let _ = ShowWindow(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
        }
    }
}

pub fn foreground_hwnd() -> isize {
    unsafe { GetForegroundWindow().0 as isize }
}
