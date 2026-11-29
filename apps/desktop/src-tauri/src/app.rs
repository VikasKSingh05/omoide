use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, RwLock};
use std::time::Instant;

use image::RgbaImage;
use omoide_core::paste::PasteController;
use omoide_core::{
    CaptureService, FocusRestorer, ForegroundProvider, OcrEngine, SearchHit, Settings, Stats, Store,
};
use omoide_windows::{
    FocusState, WindowsClipboardReader, WindowsClipboardWriter, WindowsForegroundProvider,
    WindowsKeySender, WindowsOcrEngine,
};
use serde::Serialize;
use serde_json::Value;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, State};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

struct SettingsOcrEngine {
    settings: Arc<RwLock<Settings>>,
    engine: WindowsOcrEngine,
}

impl OcrEngine for SettingsOcrEngine {
    fn recognize(&self, image: &RgbaImage) -> Result<String, String> {
        if self.settings.read().unwrap().ocr_enabled {
            self.engine.recognize(image)
        } else {
            Ok(String::new())
        }
    }
}

type Service = CaptureService<WindowsClipboardReader, WindowsForegroundProvider, SettingsOcrEngine>;
type Paster = PasteController<WindowsClipboardWriter, WindowsKeySender, SharedFocus>;

struct SharedFocus(Arc<FocusState>);

impl FocusRestorer for SharedFocus {
    fn restore(&self, hwnd: isize) {
        FocusRestorer::restore(&*self.0, hwnd);
    }
}

pub struct AppState {
    settings: Arc<RwLock<Settings>>,
    store: Arc<Store>,
    service: Arc<Service>,
    paster: Paster,
    provider: WindowsForegroundProvider,
    focus: Arc<FocusState>,
    stop: Arc<AtomicBool>,
    paused: Arc<AtomicBool>,
    hotkey: Mutex<String>,
}

impl AppState {
    fn new() -> Result<Self, String> {
        let settings = Arc::new(RwLock::new(Settings::load()));
        let store = Arc::new(Store::open(
            settings.read().unwrap().db_path(),
            settings.read().unwrap().blobs_dir(),
        )?);
        store.cleanup(settings.read().unwrap().retention_days)?;

        let provider = WindowsForegroundProvider;
        let service = Arc::new(CaptureService::new(
            settings.clone(),
            store.clone(),
            WindowsClipboardReader,
            WindowsForegroundProvider,
            SettingsOcrEngine {
                settings: settings.clone(),
                engine: WindowsOcrEngine,
            },
        ));
        let focus = Arc::new(FocusState::default());
        let paster = PasteController::new(
            WindowsClipboardWriter,
            WindowsKeySender,
            SharedFocus(focus.clone()),
            settings.read().unwrap().blobs_dir(),
        );
        let hotkey = Mutex::new(settings.read().unwrap().hotkey.clone());
        Ok(Self {
            settings,
            store,
            service,
            paster,
            provider,
            focus,
            stop: Arc::new(AtomicBool::new(false)),
            paused: Arc::new(AtomicBool::new(false)),
            hotkey,
        })
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SearchResponse {
    hits: Vec<SearchHit>,
    count: usize,
    took_ms: f64,
}

#[derive(Serialize)]
struct Ack {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    warning: Option<String>,
}

impl Ack {
    fn ok() -> Self {
        Self {
            ok: true,
            error: None,
            warning: None,
        }
    }

    fn warning(message: impl Into<String>) -> Self {
        Self {
            ok: true,
            error: None,
            warning: Some(message.into()),
        }
    }

    fn error(message: impl Into<String>) -> Self {
        Self {
            ok: false,
            error: Some(message.into()),
            warning: None,
        }
    }
}

fn show_main(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        return;
    };
    if window.is_visible().unwrap_or(false) {
        let _ = window.set_focus();
        return;
    }
    let app_name = app.state::<AppState>().provider.current().name;
    app.state::<AppState>().focus.remember(&app_name);
    let _ = window.show();
    let _ = window.set_focus();
    let _ = window.eval("window.omoideFocus && window.omoideFocus();");
}

fn hide_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.hide();
    }
}

fn register_hotkey(app: &AppHandle, shortcut: &str) -> Result<(), String> {
    app.global_shortcut()
        .on_shortcut(shortcut, |app, _, event| {
            if event.state() == ShortcutState::Pressed {
                show_main(app);
            }
        })
        .map_err(|error| format!("could not register hotkey: {error}"))
}

fn tray_label(state: &AppState) -> &'static str {
    if state.settings.read().unwrap().capture_enabled {
        "Pause capture"
    } else {
        "Resume capture"
    }
}

#[tauri::command]
fn search(state: State<'_, AppState>) -> Result<SearchResponse, String> {
    search_query(state, String::new())
}

#[tauri::command]
fn search_query(state: State<'_, AppState>, query: String) -> Result<SearchResponse, String> {
    let started = Instant::now();
    let app_name = state.focus.previous_app();
    let hits = state.store.search(
        &query,
        30,
        &app_name,
        omoide_core::store::now_ms(),
        Default::default(),
    )?;
    Ok(SearchResponse {
        count: hits.len(),
        hits,
        took_ms: started.elapsed().as_secs_f64() * 1000.0,
    })
}

#[tauri::command]
fn paste(app: AppHandle, state: State<'_, AppState>, clip_id: i64) -> Result<Ack, String> {
    let Some(clip) = state.store.get(clip_id)? else {
        return Ok(Ack::error("clip not found"));
    };
    state.service.suppress_paste(&clip.text);
    let hwnd = state.focus.take();
    hide_main(&app);
    state.paster.paste(&clip, hwnd)?;
    state.store.record_paste(clip.id)?;
    Ok(Ack::ok())
}

#[tauri::command]
fn copy_only(state: State<'_, AppState>, clip_id: i64) -> Result<Ack, String> {
    let Some(clip) = state.store.get(clip_id)? else {
        return Ok(Ack::error("clip not found"));
    };
    state.service.suppress_paste(&clip.text);
    state.paster.apply(&clip)?;
    Ok(Ack::ok())
}

#[tauri::command]
fn pin(state: State<'_, AppState>, clip_id: i64, pinned: bool) -> Result<Ack, String> {
    state.store.pin(clip_id, pinned)?;
    Ok(Ack::ok())
}

#[tauri::command]
fn delete(state: State<'_, AppState>, clip_id: i64) -> Result<Ack, String> {
    state.store.delete(clip_id)?;
    Ok(Ack::ok())
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> Result<Settings, String> {
    Ok(state.settings.read().unwrap().clone())
}

#[tauri::command]
fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    patch: Value,
) -> Result<Ack, String> {
    if !matches!(patch, Value::Object(_)) {
        return Ok(Ack::error("invalid settings"));
    }
    let old_hotkey = state.settings.read().unwrap().hotkey.clone();
    state.settings.write().unwrap().update(&patch)?;
    state.settings.read().unwrap().save()?;
    state
        .store
        .cleanup(state.settings.read().unwrap().retention_days)?;

    let new_hotkey = state.settings.read().unwrap().hotkey.clone();
    let mut warning = None;
    if new_hotkey != old_hotkey {
        app.global_shortcut().unregister(old_hotkey.as_str()).ok();
        // Keep the saved setting even when the binding is invalid; the tray still works.
        if let Err(error) = register_hotkey(&app, &new_hotkey) {
            eprintln!("hotkey registration failed: {error}");
            warning = Some(
                "Hotkey saved, but it could not be registered. Use the tray or choose another hotkey."
                    .to_owned(),
            );
        } else {
            *state.hotkey.lock().unwrap() = new_hotkey;
        }
    }
    if !state.settings.read().unwrap().capture_enabled {
        state.service.sync_sequence();
    }
    Ok(match warning {
        Some(message) => Ack::warning(message),
        None => Ack::ok(),
    })
}

#[tauri::command]
fn get_stats(state: State<'_, AppState>) -> Result<Stats, String> {
    state.store.stats()
}

#[tauri::command]
fn get_image(state: State<'_, AppState>, digest: Option<String>) -> Result<String, String> {
    Ok(state.store.blob_data_url(digest.as_deref()))
}

#[tauri::command]
fn hide(app: AppHandle) {
    hide_main(&app);
}

#[tauri::command]
fn quit(app: AppHandle) {
    app.exit(0);
}

pub fn run() {
    if omoide_core::selftest::requested() {
        std::process::exit(omoide_core::selftest::run());
    }

    if !omoide_windows::webview2::runtime_present() {
        omoide_windows::webview2::show_missing_runtime_message();
        std::process::exit(1);
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            show_main(app)
        }))
        .plugin(tauri_plugin_global_shortcut::Builder::new().build())
        .setup(|app| {
            let state = AppState::new()?;
            let onboarded = state.settings.read().unwrap().onboarded;
            let hotkey = state.hotkey.lock().unwrap().clone();
            app.manage(state);
            if let Err(error) = register_hotkey(app.handle(), &hotkey) {
                eprintln!("hotkey registration failed: {error}");
            }

            let show = MenuItem::with_id(app, "show", "Show", true, None::<&str>)?;
            let pause = MenuItem::with_id(
                app,
                "pause",
                tray_label(&app.state::<AppState>()),
                true,
                None::<&str>,
            )?;
            let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(app, &[&show, &pause, &quit])?;
            let pause_event = pause.clone();

            TrayIconBuilder::new()
                .icon(app.default_window_icon().expect("default icon").clone())
                .menu(&menu)
                .on_menu_event(move |app, event| match event.id().as_ref() {
                    "show" => show_main(app),
                    "pause" => {
                        let state = app.state::<AppState>();
                        {
                            let mut settings = state.settings.write().unwrap();
                            settings.capture_enabled = !settings.capture_enabled;
                            settings.save().ok();
                        }
                        pause_event.set_text(tray_label(&state)).ok();
                    }
                    "quit" => app.exit(0),
                    _ => {}
                })
                .build(app)?;

            let service = app.state::<AppState>().service.clone();
            let stop = app.state::<AppState>().stop.clone();
            let paused = app.state::<AppState>().paused.clone();
            std::thread::Builder::new()
                .name("omoide-capture".to_owned())
                .spawn(move || service.run(&stop, &paused))
                .map_err(|error| error.to_string())?;

            if !onboarded {
                show_main(app.handle());
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            search,
            search_query,
            paste,
            copy_only,
            pin,
            delete,
            get_settings,
            update_settings,
            get_stats,
            get_image,
            hide,
            quit,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Omoide");
}
