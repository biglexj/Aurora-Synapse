//! Preferencias persistentes de Synapse (tema, ventana, bandeja, autostart, IP LAN).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeFamily {
    #[default]
    Aurora,
    Classic,
}

impl ThemeFamily {
    pub fn id(self) -> &'static str {
        match self {
            ThemeFamily::Aurora => "aurora",
            ThemeFamily::Classic => "classic",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    System,
    Dark,
    Light,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SavedWindowBounds {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    pub theme_family: ThemeFamily,
    pub theme_mode: ThemeMode,
    pub minimize_to_tray: bool,
    pub lan_discovery: bool,
    pub pc_ip: String,
    pub window_bounds: Option<SavedWindowBounds>,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            theme_family: ThemeFamily::Aurora,
            theme_mode: ThemeMode::System,
            minimize_to_tray: true,
            lan_discovery: true,
            pc_ip: "192.168.1.121".into(),
            window_bounds: None,
        }
    }
}

pub fn config_dir() -> PathBuf {
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        return PathBuf::from(local).join("Synapse");
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".config").join("synapse");
    }
    std::env::temp_dir().join("synapse")
}

fn prefs_path() -> PathBuf {
    config_dir().join("preferences.json")
}

impl Preferences {
    pub fn load() -> Self {
        let path = prefs_path();
        let Ok(raw) = std::fs::read_to_string(&path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn save(&self) -> Result<(), String> {
        let path = prefs_path();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let body = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&path, body).map_err(|e| e.to_string())
    }
}
