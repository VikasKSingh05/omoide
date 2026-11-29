use std::env;
use std::fs;
use std::path::PathBuf;

use windows::core::HSTRING;
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};

const MISSING_RUNTIME_MESSAGE: &str = "Omoide needs the Microsoft Edge WebView2 Runtime to open its window.\n\nInstall the Evergreen WebView2 Runtime, then start Omoide again. Omoide never downloads or checks for updates by itself.";

/// Check the standard per-machine and per-user WebView2 install locations.
///
/// Tauri requires WebView2 on Windows. Checking before the window is created
/// lets us show a useful native message instead of failing silently.
pub fn runtime_present() -> bool {
    runtime_roots().iter().any(|root| {
        fs::read_dir(root).is_ok_and(|entries| {
            entries
                .flatten()
                .any(|entry| entry.path().join("msedgewebview2.exe").is_file())
        })
    })
}

pub fn show_missing_runtime_message() {
    let message = HSTRING::from(MISSING_RUNTIME_MESSAGE);
    let caption = HSTRING::from("Omoide");
    unsafe {
        let _ = MessageBoxW(None, &message, &caption, MB_ICONERROR | MB_OK);
    }
}

fn runtime_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for variable in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(base) = env::var_os(variable) {
            roots.push(
                PathBuf::from(base)
                    .join("Microsoft")
                    .join("EdgeWebView")
                    .join("Application"),
            );
        }
    }
    if let Some(local) = env::var_os("LOCALAPPDATA") {
        roots.push(
            PathBuf::from(local)
                .join("Microsoft")
                .join("EdgeWebView")
                .join("Application"),
        );
    }
    roots.push(PathBuf::from(
        r"C:\Program Files (x86)\Microsoft\EdgeWebView\Application",
    ));
    roots.sort();
    roots.dedup();
    roots
}

#[cfg(test)]
mod tests {
    use super::{runtime_roots, MISSING_RUNTIME_MESSAGE};

    #[test]
    fn checks_standard_install_locations() {
        let roots = runtime_roots();
        assert!(roots
            .iter()
            .any(|path| path.ends_with(r"Microsoft\EdgeWebView\Application")));
        assert!(MISSING_RUNTIME_MESSAGE.contains("WebView2 Runtime"));
    }
}
