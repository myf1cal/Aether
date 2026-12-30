mod benchmark;
mod gaming;
mod hardware;
mod overview;
mod processes;
mod settings;
mod system;

pub use benchmark::draw_benchmark;
pub use gaming::draw_gaming;
pub use hardware::{draw_cpu, draw_disks, draw_memory, draw_network, draw_sensors};
pub use overview::draw_overview;
pub use processes::draw_processes;
pub use settings::draw_settings;
pub use system::{draw_disk_cleanup_modal, draw_system};

use crate::benchmark::BenchState;
use crate::config::{tr, Lang, Theme, CRIT, GREEN, OK, WARN};
use crate::storage::{DiskCleanSelection, DiskJunkSizes, SpaceScanProgress};
use crate::widgets::UiAnimState;
use crate::win_sys;
use egui::Color32;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::atomic::AtomicBool;
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageId {
    Overview,
    Cpu,
    Memory,
    Disks,
    Network,
    Processes,
    Gaming,
    Sensors,
    Benchmark,
    System,
    Settings,
}

impl PageId {
    pub const ALL: [PageId; 11] = [
        PageId::Overview,
        PageId::Cpu,
        PageId::Memory,
        PageId::Disks,
        PageId::Network,
        PageId::Processes,
        PageId::Gaming,
        PageId::Sensors,
        PageId::Benchmark,
        PageId::System,
        PageId::Settings,
    ];

    pub fn key(self) -> &'static str {
        match self {
            PageId::Overview => "Overview",
            PageId::Cpu => "CPU",
            PageId::Memory => "Memory",
            PageId::Disks => "Disks",
            PageId::Network => "Network",
            PageId::Processes => "Processes",
            PageId::Gaming => "Gaming",
            PageId::Sensors => "Sensors",
            PageId::Benchmark => "Benchmark",
            PageId::System => "System",
            PageId::Settings => "Settings",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProcSort {
    #[default]
    Cpu,
    Ram,
    Name,
}

pub struct DiskCleanupModalState {
    pub open: bool,
    pub scanning: bool,
    pub selection: DiskCleanSelection,
    pub sizes: Arc<Mutex<Option<DiskJunkSizes>>>,
}

impl Default for DiskCleanupModalState {
    fn default() -> Self {
        Self {
            open: false,
            scanning: false,
            selection: DiskCleanSelection::default(),
            sizes: Arc::new(Mutex::new(None)),
        }
    }
}

pub struct PagesState {
    pub bench: Arc<Mutex<BenchState>>,
    pub bench_cur_prog: f32,
    pub bench_started_at: Option<Instant>,
    pub trim_cooldown_until: Option<Instant>,
    pub trim_freed_bytes: u64,
    pub disk_cleaning: Arc<Mutex<bool>>,
    pub disk_done_until: Option<Instant>,
    pub disk_freed_result: Arc<Mutex<Option<u64>>>,
    pub disk_freed_bytes: u64,
    pub reset_done_until: Option<Instant>,
    pub copy_done_until: Option<Instant>,
    pub settings_reset_until: Option<Instant>,
    pub cleanup_modal: DiskCleanupModalState,
    pub proc_search: String,
    pub proc_sort: ProcSort,
    pub confirm_kill: Option<(u32, Instant)>,
    pub custom_game_input: String,
    pub game_search: String,
    pub game_icons: HashMap<String, Option<egui::TextureHandle>>,
    pub autostart_enabled: bool,
    pub space_drive: String,
    pub space_scanning: Arc<AtomicBool>,
    pub space_cancel: Arc<AtomicBool>,
    pub space_progress: Arc<Mutex<Option<SpaceScanProgress>>>,
}

impl Default for PagesState {
    fn default() -> Self {
        Self {
            bench: Arc::new(Mutex::new(BenchState::default())),
            bench_cur_prog: 0.0,
            bench_started_at: None,
            trim_cooldown_until: None,
            trim_freed_bytes: 0,
            disk_cleaning: Arc::new(Mutex::new(false)),
            disk_done_until: None,
            disk_freed_result: Arc::new(Mutex::new(None)),
            disk_freed_bytes: 0,
            reset_done_until: None,
            copy_done_until: None,
            settings_reset_until: None,
            cleanup_modal: DiskCleanupModalState::default(),
            proc_search: String::new(),
            proc_sort: ProcSort::Cpu,
            confirm_kill: None,
            custom_game_input: String::new(),
            game_search: String::new(),
            game_icons: HashMap::new(),
            autostart_enabled: win_sys::is_aether_autostart_enabled(),
            space_drive: String::new(),
            space_scanning: Arc::new(AtomicBool::new(false)),
            space_cancel: Arc::new(AtomicBool::new(false)),
            space_progress: Arc::new(Mutex::new(None)),
        }
    }
}

pub struct UiCtx<'a> {
    pub lang: Lang,
    pub accent: Color32,
    pub anim: &'a mut UiAnimState,
}

#[derive(Debug, Default)]
pub struct SettingsActions {
    pub reset: bool,
    pub new_lang: Option<Lang>,
    pub new_theme: Option<Theme>,
}

pub(super) fn load_badge(pct: f64, lang: Lang) -> (&'static str, Color32) {
    if pct >= 80.0 {
        (tr(lang, "badge_heavy"), CRIT)
    } else if pct >= 45.0 {
        (tr(lang, "badge_moderate"), WARN)
    } else {
        (tr(lang, "badge_light"), GREEN)
    }
}

pub(super) fn temp_badge(c: f64, lang: Lang) -> (&'static str, Color32) {
    if c >= 85.0 {
        (tr(lang, "badge_hot"), CRIT)
    } else if c >= 70.0 {
        (tr(lang, "badge_warm"), WARN)
    } else if c >= 50.0 {
        (tr(lang, "badge_normal"), OK)
    } else {
        (tr(lang, "badge_cool"), GREEN)
    }
}

pub(super) fn ping_badge(ms: f64, lang: Lang) -> (String, Color32) {
    let unit = tr(lang, "unit_ms");
    if ms < 35.0 {
        (
            format!("{} · {:.0} {}", tr(lang, "ping_excellent"), ms, unit),
            GREEN,
        )
    } else if ms < 80.0 {
        (
            format!("{} · {:.0} {}", tr(lang, "ping_good"), ms, unit),
            OK,
        )
    } else {
        (
            format!("{} · {:.0} {}", tr(lang, "ping_high"), ms, unit),
            WARN,
        )
    }
}
