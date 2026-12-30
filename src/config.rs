use egui::Color32;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

pub const BG: Color32 = Color32::from_rgb(0x0c, 0x0d, 0x12);
pub const SIDE: Color32 = Color32::from_rgb(0x11, 0x12, 0x18);
pub const CARD: Color32 = Color32::from_rgb(0x16, 0x18, 0x20);
pub const CARD_HOVER: Color32 = Color32::from_rgb(0x1c, 0x1f, 0x29);
pub const BORDER: Color32 = Color32::from_rgb(0x23, 0x26, 0x34);
pub const LINE: Color32 = Color32::from_rgb(0x27, 0x2a, 0x37);
pub const TEXT: Color32 = Color32::from_rgb(0xf4, 0xf4, 0xf6);
pub const SUBTEXT: Color32 = Color32::from_rgb(0xb4, 0xb7, 0xc5);
pub const DIM: Color32 = Color32::from_rgb(0x8a, 0x8d, 0x9e);

pub const OK: Color32 = Color32::from_rgb(0x38, 0xbd, 0xf8);
pub const WARN: Color32 = Color32::from_rgb(0xfb, 0xbf, 0x24);
pub const CRIT: Color32 = Color32::from_rgb(0xf4, 0x3f, 0x5e);
pub const GREEN: Color32 = Color32::from_rgb(0x34, 0xd3, 0x99);
pub const TOOLTIP_BG: Color32 = Color32::from_rgb(0x1e, 0x20, 0x2a);

pub const INTERVAL_MS: u64 = 1000;
pub const GAME_INTERVAL_MS: u64 = 2000;
pub const CPU_SMOOTH: f64 = 0.25;
pub const SENSOR_SMOOTH: f64 = 0.25;
pub const HIST: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Lang {
    EN,
    RU,
}

impl Lang {
    pub fn label(self) -> &'static str {
        match self {
            Lang::EN => "English",
            Lang::RU => "Русский",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Theme {
    Indigo,
    Emerald,
    Rose,
    Mono,
}

impl Theme {
    pub const ALL: [Theme; 4] = [Theme::Indigo, Theme::Emerald, Theme::Rose, Theme::Mono];

    pub fn accent(self) -> Color32 {
        match self {
            Theme::Indigo => Color32::from_rgb(0x63, 0x66, 0xf1),
            Theme::Emerald => Color32::from_rgb(0x10, 0xb9, 0x81),
            Theme::Rose => Color32::from_rgb(0xf4, 0x3f, 0x5e),
            Theme::Mono => Color32::from_rgb(0xa1, 0xa1, 0xaa),
        }
    }

    pub fn rgb(self) -> (u8, u8, u8) {
        let c = self.accent();
        (c.r(), c.g(), c.b())
    }

    pub fn name_key(self) -> &'static str {
        match self {
            Theme::Indigo => "theme_indigo",
            Theme::Emerald => "theme_emerald",
            Theme::Rose => "theme_rose",
            Theme::Mono => "theme_mono",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum HomeViewMode {
    #[default]
    Standard,
    New,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum PulseMode {
    #[default]
    Ecg,
    Spectrum,
    Wave,
}

impl PulseMode {
    pub fn next(self) -> Self {
        match self {
            PulseMode::Ecg => PulseMode::Spectrum,
            PulseMode::Spectrum => PulseMode::Wave,
            PulseMode::Wave => PulseMode::Ecg,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum OverlayCorner {
    TopLeft,
    #[default]
    TopRight,
    BottomLeft,
    BottomRight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum OverlaySize {
    Compact,
    #[default]
    Normal,
    Large,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppSettings {
    #[serde(default = "default_lang")]
    pub lang: Lang,
    #[serde(default = "default_theme")]
    pub theme: Theme,
    #[serde(default = "default_true")]
    pub auto_game_mode: bool,
    #[serde(default = "default_true")]
    pub hotkeys_enabled: bool,
    #[serde(default = "default_true")]
    pub start_in_tray: bool,
    #[serde(default = "default_true")]
    pub minimize_to_tray: bool,
    #[serde(default = "default_poll_ms")]
    pub poll_interval_ms: u64,
    #[serde(default = "default_true")]
    pub enable_ping_monitor: bool,
    #[serde(default)]
    pub home_view_mode: HomeViewMode,
    #[serde(default)]
    pub pulse_mode: PulseMode,
    #[serde(default = "default_true")]
    pub show_mood_banner: bool,
    #[serde(default = "default_true")]
    pub show_core_heatmap: bool,
    #[serde(default = "default_true")]
    pub enable_animations: bool,
    #[serde(default)]
    pub overlay_corner: OverlayCorner,
    #[serde(default)]
    pub overlay_size: OverlaySize,
    #[serde(default = "default_true")]
    pub overlay_show_fps: bool,
    #[serde(default = "default_true")]
    pub overlay_show_ping: bool,
    #[serde(default = "default_true")]
    pub overlay_show_gpu: bool,
    #[serde(default = "default_true")]
    pub overlay_show_cpu_ram: bool,
    #[serde(default = "default_true")]
    pub overlay_show_net: bool,
    #[serde(default)]
    pub overlay_auto_in_game: bool,
    #[serde(default)]
    pub custom_games: Vec<String>,
    #[serde(default)]
    pub custom_game_paths: BTreeMap<String, String>,
    #[serde(default)]
    pub disabled_games: Vec<String>,
}

fn default_lang() -> Lang {
    Lang::EN
}
fn default_theme() -> Theme {
    Theme::Indigo
}
fn default_true() -> bool {
    true
}
fn default_poll_ms() -> u64 {
    INTERVAL_MS
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            lang: Lang::EN,
            theme: Theme::Indigo,
            auto_game_mode: true,
            hotkeys_enabled: true,
            start_in_tray: true,
            minimize_to_tray: true,
            poll_interval_ms: INTERVAL_MS,
            enable_ping_monitor: true,
            home_view_mode: HomeViewMode::Standard,
            pulse_mode: PulseMode::Ecg,
            show_mood_banner: true,
            show_core_heatmap: true,
            enable_animations: true,
            overlay_corner: OverlayCorner::TopRight,
            overlay_size: OverlaySize::Normal,
            overlay_show_fps: true,
            overlay_show_ping: true,
            overlay_show_gpu: true,
            overlay_show_cpu_ram: true,
            overlay_show_net: true,
            overlay_auto_in_game: false,
            custom_games: Vec::new(),
            custom_game_paths: BTreeMap::new(),
            disabled_games: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OverlayOptions {
    pub corner: OverlayCorner,
    pub size: OverlaySize,
    pub show_fps: bool,
    pub show_ping: bool,
    pub show_gpu: bool,
    pub show_cpu_ram: bool,
    pub show_net: bool,
}

impl AppSettings {
    pub fn overlay_options(&self) -> OverlayOptions {
        OverlayOptions {
            corner: self.overlay_corner,
            size: self.overlay_size,
            show_fps: self.overlay_show_fps,
            show_ping: self.overlay_show_ping,
            show_gpu: self.overlay_show_gpu,
            show_cpu_ram: self.overlay_show_cpu_ram,
            show_net: self.overlay_show_net,
        }
    }
}

pub fn app_base_dir() -> PathBuf {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."))
}

pub fn settings_path() -> PathBuf {
    app_base_dir().join("settings.json")
}

impl AppSettings {
    pub fn load() -> Self {
        let path = settings_path();
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(parsed) = serde_json::from_str::<AppSettings>(&raw) {
                return parsed;
            }
        }
        Self::default()
    }

    pub fn save(&self) {
        let path = settings_path();
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, json);
        }
    }
}

pub fn level_color(v: f32) -> Color32 {
    if v >= 90.0 {
        CRIT
    } else if v >= 75.0 {
        WARN
    } else {
        OK
    }
}

pub fn temp_color(c: f64) -> Color32 {
    if c >= 85.0 {
        CRIT
    } else if c >= 70.0 {
        WARN
    } else {
        GREEN
    }
}

pub fn blend_color(c1: Color32, c2: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let r = c1.r() as f32 + (c2.r() as f32 - c1.r() as f32) * t;
    let g = c1.g() as f32 + (c2.g() as f32 - c1.g() as f32) * t;
    let b = c1.b() as f32 + (c2.b() as f32 - c1.b() as f32) * t;
    let a = c1.a() as f32 + (c2.a() as f32 - c1.a() as f32) * t;
    Color32::from_rgba_unmultiplied(
        r.round().clamp(0.0, 255.0) as u8,
        g.round().clamp(0.0, 255.0) as u8,
        b.round().clamp(0.0, 255.0) as u8,
        a.round().clamp(0.0, 255.0) as u8,
    )
}

pub fn with_alpha(c: Color32, alpha: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha)
}

pub use crate::i18n::*;
