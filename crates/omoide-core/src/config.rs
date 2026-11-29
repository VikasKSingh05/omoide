use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub fn data_dir() -> PathBuf {
    if let Some(root) = env::var_os("OMOIDE_HOME") {
        return PathBuf::from(root).expand_home();
    }
    if let Some(appdata) = env::var_os("APPDATA") {
        return PathBuf::from(appdata).join("Omoide");
    }
    dirs_home().join(".omoide")
}

fn dirs_home() -> PathBuf {
    env::var_os("USERPROFILE")
        .or_else(|| env::var_os("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

trait ExpandHome {
    fn expand_home(self) -> PathBuf;
}

impl ExpandHome for PathBuf {
    fn expand_home(self) -> PathBuf {
        let text = self.to_string_lossy();
        if let Some(rest) = text.strip_prefix("~\\").or_else(|| text.strip_prefix("~/")) {
            dirs_home().join(rest)
        } else {
            self
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub hotkey: String,
    pub theme: String,
    pub onboarded: bool,
    pub capture_enabled: bool,
    pub ocr_enabled: bool,
    pub retention_days: i64,
    pub store_titles: bool,
    pub redact_agent: bool,
    pub mcp_enabled: bool,
    pub excluded_apps: Vec<String>,
    pub poll_ms: i64,
    pub max_text_bytes: usize,
    pub max_image_bytes: usize,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            hotkey: "ctrl+shift+v".to_owned(),
            theme: "dark".to_owned(),
            onboarded: false,
            capture_enabled: true,
            ocr_enabled: true,
            retention_days: 90,
            store_titles: false,
            redact_agent: true,
            mcp_enabled: false,
            excluded_apps: Vec::new(),
            poll_ms: 250,
            max_text_bytes: 100_000,
            max_image_bytes: 10_000_000,
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        Self::load_from(data_dir().join("settings.json"))
    }

    pub fn load_from(path: impl AsRef<Path>) -> Self {
        let mut settings = Self::default();
        let Ok(raw) = fs::read_to_string(path) else {
            return settings;
        };
        let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&raw) else {
            return settings;
        };
        settings.apply(&map);
        settings
    }

    pub fn save(&self) -> Result<(), String> {
        self.save_to(data_dir().join("settings.json"))
    }

    pub fn save_to(&self, path: impl AsRef<Path>) -> Result<(), String> {
        let path = path.as_ref();
        let parent = path.parent().unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        let tmp = path.with_extension("json.tmp");
        let body = serde_json::to_string_pretty(self).map_err(|error| error.to_string())?;
        fs::write(&tmp, body).map_err(|error| error.to_string())?;
        fs::rename(&tmp, path).map_err(|error| error.to_string())?;
        Ok(())
    }

    pub fn update(&mut self, patch: &Value) -> Result<(), String> {
        let Value::Object(map) = patch else {
            return Err("settings patch must be an object".to_owned());
        };
        self.apply(map);
        Ok(())
    }

    pub fn db_path(&self) -> PathBuf {
        data_dir().join("omoide.sqlite3")
    }

    pub fn blobs_dir(&self) -> PathBuf {
        data_dir().join("blobs")
    }

    fn apply(&mut self, map: &Map<String, Value>) {
        macro_rules! assign {
            ($field:ident, $ty:ty) => {
                if let Some(value) = map.get(stringify!($field)) {
                    if let Ok(value) = serde_json::from_value::<$ty>(value.clone()) {
                        self.$field = value;
                    }
                }
            };
        }
        assign!(hotkey, String);
        assign!(theme, String);
        assign!(onboarded, bool);
        assign!(capture_enabled, bool);
        assign!(ocr_enabled, bool);
        assign!(retention_days, i64);
        assign!(store_titles, bool);
        assign!(redact_agent, bool);
        assign!(mcp_enabled, bool);
        assign!(excluded_apps, Vec<String>);
        assign!(poll_ms, i64);
        assign!(max_text_bytes, usize);
        assign!(max_image_bytes, usize);
    }
}
