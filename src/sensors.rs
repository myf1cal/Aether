use crate::config::{tr, AppSettings, Lang, CPU_SMOOTH, GAME_INTERVAL_MS, HIST, SENSOR_SMOOTH};
use crate::gaming::GamingService;
use crate::overlay::HudOverlay;
use crate::tray::TrayController;
use crate::win_sys::{
    self, BatteryStatus, DiscoveredGame, DiskIoTotals, GpuDeviceMetrics, NvmlClient,
    PhysicalDiskInfo, PowerPlan, WmiHwmClient,
};
use parking_lot::{Mutex, RwLock};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use sysinfo::{Components, Disks, Networks, ProcessesToUpdate, System};

const GAME_EXES: &[&str] = &[
    "eldenring.exe",
    "risk of rain 2.exe",
    "sekiro.exe",
    "darksoulsiii.exe",
    "terraria.exe",
    "tmodloader.exe",
    "dota2.exe",
    "rustclient.exe",
    "projectzomboid64.exe",
    "valheim.exe",
    "javaw.exe",
    "osu!.exe",
    "cs2.exe",
    "valorant-win64-shipping.exe",
    "cyberpunk2077.exe",
    "witcher3.exe",
    "gtav.exe",
    "rdr2.exe",
    "bg3.exe",
    "bg3_dx11.exe",
    "helldivers2.exe",
    "apex_legends.exe",
    "r5apex.exe",
    "fortniteclient-win64-shipping.exe",
    "robloxplayerbeta.exe",
    "hollow_knight.exe",
    "celeste.exe",
    "hades.exe",
    "hades2.exe",
];

const GAME_PATH_MARKERS: &[&str] = &[
    "\\steamapps\\common\\",
    "\\epic games\\",
    "\\riot games\\",
    "\\gog games\\",
];

const NON_GAME_EXES: &[&str] = &[
    "steam.exe",
    "steamwebhelper.exe",
    "epicgameslauncher.exe",
    "wallpaper32.exe",
    "wallpaper64.exe",
    "obs64.exe",
    "discord.exe",
    "code.exe",
    "python.exe",
    "pythonw.exe",
];

#[derive(Debug, Clone)]
pub struct DiskVolumeInfo {
    pub mount: String,
    pub fs: String,
    pub total: u64,
    pub used: u64,
    pub percent: f64,
}

#[derive(Debug, Clone)]
pub struct ProcessItem {
    pub pid: u32,
    pub name: String,
    pub exe_path: String,
    pub cpu_pct: f32,
    pub mem_bytes: u64,
}

#[derive(Debug, Clone, Default)]
pub struct HardwareSpecs {
    pub cpu_model: String,
    pub phys_cores: usize,
    pub logical_threads: usize,
    pub gpu: String,
    pub gpu_vram_bytes: u64,
    pub mobo: String,
    pub bios: String,
    pub ram_total: u64,
    pub ram_speed_mhz: Option<u32>,
    pub drives: Vec<(String, u64)>,
    pub physical_disks: Vec<PhysicalDiskInfo>,
    pub display_res: String,
    pub hostname: String,
    pub os_name: String,
    pub arch: String,
    pub boot_time_str: String,
}

#[derive(Debug, Clone)]
pub struct TelemetrySnapshot {
    pub cpu: Option<f64>,
    pub per_cpu: Vec<f64>,
    pub freq_smooth: Option<f64>,
    pub freq_max: Option<f64>,
    pub mem_total: u64,
    pub mem_used: u64,
    pub mem_avail: u64,
    pub mem_pct: Option<f64>,
    pub swap_total: u64,
    pub swap_used: u64,
    pub swap_pct: Option<f64>,
    pub procs: usize,
    pub top_processes: Vec<ProcessItem>,
    pub fullscreen_pids: HashSet<u32>,
    pub ctx_per_sec: Option<f64>,
    pub irq_per_sec: Option<f64>,
    pub disk_io: Option<DiskIoTotals>,
    pub disk_read_rate: Option<f64>,
    pub disk_write_rate: Option<f64>,
    pub net_bytes_recv: u64,
    pub net_bytes_sent: u64,
    pub net_pkts_recv: u64,
    pub net_pkts_sent: u64,
    pub net_down_rate: Option<f64>,
    pub net_up_rate: Option<f64>,
    pub ping_ms: Option<f64>,
    pub ping_checked: bool,
    pub nic_rates: BTreeMap<String, (f64, f64)>,
    pub nic_info: BTreeMap<String, (String, u64)>,
    pub parts: Vec<DiskVolumeInfo>,
    pub gpus: Vec<GpuDeviceMetrics>,
    pub gpu_load: Option<f64>,
    pub temps: BTreeMap<String, f64>,
    pub gpu_temps: BTreeMap<String, f64>,
    pub fans: BTreeMap<String, f64>,
    pub power: BTreeMap<String, f64>,
    pub battery: Option<BatteryStatus>,
    pub power_plan: PowerPlan,
    pub peak_cpu: f64,
    pub peak_gpu_temp: f64,
    pub active_game: Option<String>,
    pub hist_cpu: VecDeque<f64>,
    pub hist_mem: VecDeque<f64>,
    pub hist_gpu: VecDeque<f64>,
    pub hist_down: VecDeque<f64>,
    pub hist_up: VecDeque<f64>,
    pub hist_dr: VecDeque<f64>,
    pub hist_dw: VecDeque<f64>,
}

impl Default for TelemetrySnapshot {
    fn default() -> Self {
        let zero_hist = || VecDeque::from(vec![0.0; HIST]);
        Self {
            cpu: None,
            per_cpu: Vec::new(),
            freq_smooth: None,
            freq_max: None,
            mem_total: 0,
            mem_used: 0,
            mem_avail: 0,
            mem_pct: None,
            swap_total: 0,
            swap_used: 0,
            swap_pct: None,
            procs: 0,
            top_processes: Vec::new(),
            fullscreen_pids: HashSet::new(),
            ctx_per_sec: None,
            irq_per_sec: None,
            disk_io: None,
            disk_read_rate: None,
            disk_write_rate: None,
            net_bytes_recv: 0,
            net_bytes_sent: 0,
            net_pkts_recv: 0,
            net_pkts_sent: 0,
            net_down_rate: None,
            net_up_rate: None,
            ping_ms: None,
            ping_checked: false,
            nic_rates: BTreeMap::new(),
            nic_info: BTreeMap::new(),
            parts: Vec::new(),
            gpus: Vec::new(),
            gpu_load: None,
            temps: BTreeMap::new(),
            gpu_temps: BTreeMap::new(),
            fans: BTreeMap::new(),
            power: BTreeMap::new(),
            battery: None,
            power_plan: PowerPlan::Balanced,
            peak_cpu: 0.0,
            peak_gpu_temp: 0.0,
            active_game: None,
            hist_cpu: zero_hist(),
            hist_mem: zero_hist(),
            hist_gpu: zero_hist(),
            hist_down: zero_hist(),
            hist_up: zero_hist(),
            hist_dr: zero_hist(),
            hist_dw: zero_hist(),
        }
    }
}

pub fn best_cpu_temp(temps: &BTreeMap<String, f64>) -> Option<f64> {
    if temps.is_empty() {
        return None;
    }
    for (k, &v) in temps {
        let lk = k.to_lowercase();
        if lk.contains("cpu")
            || lk.contains("package")
            || lk.contains("core")
            || lk.contains("tctl")
            || lk.contains("tdie")
        {
            return Some(v);
        }
    }
    for (k, &v) in temps {
        let lk = k.to_lowercase();
        if !lk.contains("gpu")
            && !lk.contains("nvidia")
            && !lk.contains("geforce")
            && !lk.contains("rtx")
            && !lk.contains("gtx")
            && !lk.contains("radeon")
        {
            return Some(v);
        }
    }
    None
}

pub fn hb(bytes: f64) -> String {
    hb_lang(bytes, Lang::EN)
}

pub fn hb_lang(bytes: f64, lang: Lang) -> String {
    let mut n = bytes.max(0.0);
    let units = match lang {
        Lang::EN => ["B", "KB", "MB", "GB", "TB"],
        Lang::RU => ["Б", "КБ", "МБ", "ГБ", "ТБ"],
    };
    for (idx, u) in units.iter().enumerate() {
        if n < 1024.0 || idx == units.len() - 1 {
            if idx == 0 {
                return format!("{:.0} {}", n, u);
            }
            return format!("{:.2} {}", n, u);
        }
        n /= 1024.0;
    }
    format!("{:.2} {}", n, units[4])
}

pub fn hr_lang(rate: Option<f64>, lang: Lang) -> String {
    let suffix = tr(lang, "per_sec");
    match rate {
        Some(v) => format!("{}{}", hb_lang(v, lang), suffix),
        None => "--".to_string(),
    }
}

pub fn fmt_up_sec_lang(secs: u64, lang: Lang) -> String {
    let d = secs / 86400;
    let r = secs % 86400;
    let h = r / 3600;
    let r = r % 3600;
    let m = r / 60;
    let s = r % 60;
    match lang {
        Lang::EN => {
            if d > 0 {
                format!("{}d {}h {:02}m {:02}s", d, h, m, s)
            } else {
                format!("{}h {:02}m {:02}s", h, m, s)
            }
        }
        Lang::RU => {
            if d > 0 {
                format!("{}д {}ч {:02}м {:02}с", d, h, m, s)
            } else {
                format!("{}ч {:02}м {:02}с", h, m, s)
            }
        }
    }
}

pub fn fmt_u64_commas(n: u64) -> String {
    let s = n.to_string();
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len() + s.len() / 3);
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (bytes.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

pub fn fmt_f64_commas_2(val: f64) -> String {
    let neg = val < 0.0;
    let abs = val.abs();
    let whole = abs.trunc() as u64;
    let frac = ((abs - abs.trunc()) * 100.0).round() as u64;
    let (whole, frac) = if frac >= 100 {
        (whole + 1, 0)
    } else {
        (whole, frac)
    };
    if neg {
        format!("-{}.{:02}", fmt_u64_commas(whole), frac)
    } else {
        format!("{}.{:02}", fmt_u64_commas(whole), frac)
    }
}

pub fn collect_static_specs(nvml_gpu_spec: Option<(String, u64)>) -> HardwareSpecs {
    let mut sys = System::new();
    sys.refresh_memory();
    sys.refresh_cpu_all();

    let cpu_model = win_sys::read_cpu_name();
    let phys_cores = sys
        .physical_core_count()
        .unwrap_or_else(|| sys.cpus().len());
    let logical_threads = sys.cpus().len().max(1);
    let (mobo, bios) = win_sys::read_mobo_and_bios();

    let (gpu, gpu_vram_bytes) = match nvml_gpu_spec {
        Some((name, vram)) => (name, vram),
        None => (win_sys::read_registry_gpu().unwrap_or_default(), 0),
    };

    let disks = Disks::new_with_refreshed_list();
    let mut drives = Vec::new();
    for d in disks.list() {
        if d.total_space() == 0 {
            continue;
        }
        let mount = d
            .mount_point()
            .to_string_lossy()
            .trim_end_matches(['\\', '/'])
            .to_string();
        if !mount.is_empty() {
            drives.push((mount, d.total_space()));
        }
    }

    let (sw, sh) = win_sys::query_screen_resolution();
    let display_res = if sw > 0 && sh > 0 {
        format!("{} × {}", sw, sh)
    } else {
        String::new()
    };

    let boot_ts = System::boot_time() as i64;
    let boot_time_str = chrono::DateTime::from_timestamp(boot_ts, 0)
        .map(|dt| {
            dt.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|| "?".to_string());

    HardwareSpecs {
        cpu_model,
        phys_cores,
        logical_threads,
        gpu,
        gpu_vram_bytes,
        mobo,
        bios,
        ram_total: sys.total_memory(),
        ram_speed_mhz: None,
        drives,
        physical_disks: Vec::new(),
        display_res,
        hostname: System::host_name().unwrap_or_else(|| "?".to_string()),
        os_name: win_sys::read_windows_os_version(),
        arch: std::env::consts::ARCH.to_uppercase(),
        boot_time_str,
    }
}

fn detect_running_game(
    sys: &System,
    custom_games: &[String],
    discovered_games: &[DiscoveredGame],
    disabled_games: &[String],
) -> Option<String> {
    for proc_info in sys.processes().values() {
        let name_os = proc_info.name().to_string_lossy();
        let pname = name_os.to_lowercase();
        if pname.is_empty()
            || NON_GAME_EXES.contains(&pname.as_str())
            || win_sys::is_excluded_non_game_exe(&pname)
            || disabled_games.iter().any(|d| d == &pname)
        {
            continue;
        }

        if let Some(disc) = discovered_games.iter().find(|g| g.exe_name == pname) {
            return Some(disc.title.chars().take(24).collect());
        }

        if GAME_EXES.contains(&pname.as_str()) || custom_games.iter().any(|cg| cg == &pname) {
            let clean = Path::new(name_os.as_ref())
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| name_os.to_string());
            return Some(clean.chars().take(24).collect());
        }

        if let Some(exe) = proc_info.exe() {
            let exe_lower = exe.to_string_lossy().to_lowercase();
            if GAME_PATH_MARKERS.iter().any(|m| exe_lower.contains(m))
                && !pname.contains("crash")
                && !pname.contains("helper")
                && !pname.contains("redist")
                && !pname.contains("launcher")
            {
                let clean = Path::new(name_os.as_ref())
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_else(|| name_os.to_string());
                return Some(clean.chars().take(24).collect());
            }
        }
    }
    None
}

struct TelemetryShared {
    auto_game_mode: AtomicBool,
    poll_interval_ms: AtomicU64,
    ping_enabled: AtomicBool,
    overlay_auto_in_game: AtomicBool,
    overlay: Mutex<Option<Arc<HudOverlay>>>,
    lang: Mutex<Lang>,
    ping_state: Mutex<(Option<f64>, bool)>,
    reset_requested: AtomicBool,
    stop_flag: AtomicBool,
}

pub struct TelemetryService {
    pub snapshot: Arc<RwLock<TelemetrySnapshot>>,
    pub specs: Arc<RwLock<HardwareSpecs>>,
    shared: Arc<TelemetryShared>,
}

impl TelemetryService {
    pub fn start(
        egui_ctx: egui::Context,
        tray: Arc<TrayController>,
        gaming: GamingService,
        settings: &AppSettings,
    ) -> Self {
        let snapshot = Arc::new(RwLock::new(TelemetrySnapshot::default()));
        let specs = Arc::new(RwLock::new(collect_static_specs(None)));

        let shared = Arc::new(TelemetryShared {
            auto_game_mode: AtomicBool::new(settings.auto_game_mode),
            poll_interval_ms: AtomicU64::new(settings.poll_interval_ms.clamp(500, 2000)),
            ping_enabled: AtomicBool::new(settings.enable_ping_monitor),
            overlay_auto_in_game: AtomicBool::new(settings.overlay_auto_in_game),
            overlay: Mutex::new(None),
            lang: Mutex::new(settings.lang),
            ping_state: Mutex::new((None, false)),
            reset_requested: AtomicBool::new(false),
            stop_flag: AtomicBool::new(false),
        });

        let ping_shared = Arc::clone(&shared);
        std::thread::Builder::new()
            .name("aether-ping".into())
            .spawn(move || run_ping_loop(&ping_shared))
            .ok();

        let loop_shared = Arc::clone(&shared);
        let loop_snap = Arc::clone(&snapshot);
        let loop_specs = Arc::clone(&specs);
        std::thread::Builder::new()
            .name("aether-telemetry".into())
            .spawn(move || {
                run_telemetry_loop(loop_shared, loop_snap, loop_specs, egui_ctx, tray, gaming);
            })
            .ok();

        Self {
            snapshot,
            specs,
            shared,
        }
    }

    pub fn attach_overlay(&self, overlay: Arc<HudOverlay>) {
        *self.shared.overlay.lock() = Some(overlay);
    }

    pub fn set_auto_game_mode(&self, enabled: bool) {
        self.shared.auto_game_mode.store(enabled, Ordering::SeqCst);
    }

    pub fn set_poll_interval_ms(&self, ms: u64) {
        self.shared
            .poll_interval_ms
            .store(ms.clamp(500, 2000), Ordering::SeqCst);
    }

    pub fn set_ping_enabled(&self, enabled: bool) {
        self.shared.ping_enabled.store(enabled, Ordering::SeqCst);
        if !enabled {
            let mut s = self.snapshot.write();
            s.ping_ms = None;
            s.ping_checked = false;
        }
    }

    pub fn set_overlay_auto_in_game(&self, enabled: bool) {
        self.shared
            .overlay_auto_in_game
            .store(enabled, Ordering::SeqCst);
    }

    pub fn set_lang(&self, new_lang: Lang) {
        *self.shared.lang.lock() = new_lang;
    }

    pub fn set_power_plan_cached(&self, plan: PowerPlan) {
        self.snapshot.write().power_plan = plan;
    }

    pub fn reset_history(&self) {
        self.shared.reset_requested.store(true, Ordering::SeqCst);
        let mut s = self.snapshot.write();
        s.hist_cpu = VecDeque::from(vec![0.0; HIST]);
        s.hist_mem = VecDeque::from(vec![0.0; HIST]);
        s.hist_gpu = VecDeque::from(vec![0.0; HIST]);
        s.hist_down = VecDeque::from(vec![0.0; HIST]);
        s.hist_up = VecDeque::from(vec![0.0; HIST]);
        s.hist_dr = VecDeque::from(vec![0.0; HIST]);
        s.hist_dw = VecDeque::from(vec![0.0; HIST]);
        s.peak_cpu = s.cpu.unwrap_or(0.0);
        s.peak_gpu_temp = 0.0;
    }

    pub fn stop(&self) {
        self.shared.stop_flag.store(true, Ordering::SeqCst);
    }
}

fn run_ping_loop(shared: &TelemetryShared) {
    while !shared.stop_flag.load(Ordering::Relaxed) {
        if shared.ping_enabled.load(Ordering::Relaxed) {
            let rtt = win_sys::measure_tcp_ping_ms();
            *shared.ping_state.lock() = (rtt, true);
        } else {
            *shared.ping_state.lock() = (None, false);
        }
        for _ in 0..40 {
            if shared.stop_flag.load(Ordering::Relaxed) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

struct EmaMap(HashMap<String, f64>);

impl EmaMap {
    fn new() -> Self {
        Self(HashMap::new())
    }

    fn smooth(&mut self, key: &str, val: f64) -> f64 {
        let entry = self.0.entry(key.to_string()).or_insert(val);
        *entry = SENSOR_SMOOTH * val + (1.0 - SENSOR_SMOOTH) * (*entry);
        *entry
    }
}

fn push_hist(q: &mut VecDeque<f64>, val: f64) {
    if q.len() >= HIST {
        q.pop_front();
    }
    q.push_back(val);
}

fn collect_top_processes(sys: &System, logical_cores: usize) -> Vec<ProcessItem> {
    let norm_div = logical_cores as f32;
    let mut list: Vec<ProcessItem> = sys
        .processes()
        .values()
        .filter_map(|p| {
            let pid = p.pid().as_u32();
            if pid <= 4 {
                return None;
            }
            let name = p.name().to_string_lossy().to_string();
            if name.is_empty() || name.eq_ignore_ascii_case("System Idle Process") {
                return None;
            }
            let exe_path = p
                .exe()
                .map(|e| e.to_string_lossy().to_string())
                .unwrap_or_default();
            Some(ProcessItem {
                pid,
                name,
                exe_path,
                cpu_pct: (p.cpu_usage() / norm_div).clamp(0.0, 100.0),
                mem_bytes: p.memory(),
            })
        })
        .collect();
    list.sort_by(|a, b| {
        b.cpu_pct
            .partial_cmp(&a.cpu_pct)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| b.mem_bytes.cmp(&a.mem_bytes))
    });
    list.truncate(80);
    list
}

fn refresh_disk_volumes(disks: &mut Disks) -> Vec<DiskVolumeInfo> {
    disks.refresh_list();
    disks.refresh();
    disks
        .list()
        .iter()
        .filter_map(|d| {
            let total = d.total_space();
            if total == 0 {
                return None;
            }
            let used = total.saturating_sub(d.available_space());
            Some(DiskVolumeInfo {
                mount: d.mount_point().to_string_lossy().to_string(),
                fs: d.file_system().to_string_lossy().to_string(),
                total,
                used,
                percent: (used as f64 / total as f64) * 100.0,
            })
        })
        .collect()
}

fn build_tray_tooltip(
    lang: Lang,
    cpu: Option<f64>,
    mem: Option<f64>,
    gpu_temp: Option<f64>,
    in_game: bool,
) -> String {
    let mut parts = vec!["Aether".to_string()];
    if let Some(c) = cpu {
        let lbl = if lang == Lang::RU { "ЦП" } else { "CPU" };
        parts.push(format!("{} {:.0}%", lbl, c));
    }
    if let Some(m) = mem {
        let lbl = if lang == Lang::RU { "ОЗУ" } else { "RAM" };
        parts.push(format!("{} {:.0}%", lbl, m));
    }
    if let Some(g) = gpu_temp {
        parts.push(format!("GPU {:.0}°C", g));
    }
    if in_game {
        parts.push(format!("[{}]", tr(lang, "game_mode_active")));
    }
    parts.join(" · ")
}

fn run_telemetry_loop(
    shared: Arc<TelemetryShared>,
    snapshot: Arc<RwLock<TelemetrySnapshot>>,
    specs: Arc<RwLock<HardwareSpecs>>,
    egui_ctx: egui::Context,
    tray: Arc<TrayController>,
    gaming: GamingService,
) {
    let mut sys = System::new_all();
    let mut disks = Disks::new_with_refreshed_list();
    let mut networks = Networks::new_with_refreshed_list();
    let mut components = Components::new_with_refreshed_list();

    let nvml = NvmlClient::new();
    let mut wmi_hwm = WmiHwmClient::new();

    let initial_gpu = nvml.query();
    let ram_speed_mhz = WmiHwmClient::query_ram_speed_mhz();
    let physical_disks = WmiHwmClient::query_physical_disks();
    {
        let mut sp = specs.write();
        if let Some(dev) = initial_gpu.devices.first() {
            sp.gpu = dev.name.clone();
            sp.gpu_vram_bytes = dev.vram_total;
        }
        sp.ram_speed_mhz = ram_speed_mhz;
        sp.physical_disks = physical_disks;
    }

    sys.refresh_cpu_usage();
    std::thread::sleep(Duration::from_millis(220));

    let mut tick_count: u64 = 0;
    let mut t_prev = Instant::now();
    let mut per_avg: Vec<f64> = Vec::new();
    let mut ema = EmaMap::new();
    let mut ctx_irq_prev: Option<(u64, u64)> = None;
    let mut disk_io_prev: Option<DiskIoTotals> = None;
    let mut net_prev: Option<(u64, u64)> = None;
    let mut nic_prev: HashMap<String, (u64, u64)> = HashMap::new();
    let mut active_game: Option<String> = None;
    let mut overlay_shown_by_game = false;
    let mut peak_cpu: f64 = 0.0;
    let mut peak_gpu_temp: f64 = 0.0;
    let mut power_plan = win_sys::get_active_power_plan();
    let mut fullscreen_pids: HashSet<u32> = HashSet::new();

    while !shared.stop_flag.load(Ordering::Relaxed) {
        if shared.reset_requested.swap(false, Ordering::SeqCst) {
            peak_cpu = snapshot.read().cpu.unwrap_or(0.0);
            peak_gpu_temp = 0.0;
        }

        tick_count += 1;
        let now = Instant::now();
        let dt = now.duration_since(t_prev).as_secs_f64().max(1e-3);
        t_prev = now;

        sys.refresh_cpu_usage();
        sys.refresh_memory();
        sys.refresh_processes(ProcessesToUpdate::All, true);

        let raw_per: Vec<f64> = sys.cpus().iter().map(|c| c.cpu_usage() as f64).collect();
        let logical_cores = raw_per.len().max(1);
        let top_processes = collect_top_processes(&sys, logical_cores);

        if tick_count % 5 == 1 {
            fullscreen_pids = win_sys::get_fullscreen_window_pids();
            if shared.auto_game_mode.load(Ordering::Relaxed) {
                let (custom_list, discovered_list, disabled_list) = gaming.detection_lists();
                let detected =
                    detect_running_game(&sys, &custom_list, &discovered_list, &disabled_list);
                if detected.is_some() && detected != active_game {
                    let _ = win_sys::empty_all_working_sets();
                    peak_cpu = 0.0;
                    peak_gpu_temp = 0.0;
                    if shared.overlay_auto_in_game.load(Ordering::Relaxed) {
                        if let Some(ov) = shared.overlay.lock().as_ref().cloned() {
                            if !ov.is_visible() {
                                ov.set_visible(true);
                                overlay_shown_by_game = true;
                            }
                        }
                    }
                } else if detected.is_none() && active_game.is_some() && overlay_shown_by_game {
                    if let Some(ov) = shared.overlay.lock().as_ref().cloned() {
                        ov.set_visible(false);
                    }
                    overlay_shown_by_game = false;
                }
                active_game = detected;
            } else {
                if overlay_shown_by_game {
                    if let Some(ov) = shared.overlay.lock().as_ref().cloned() {
                        ov.set_visible(false);
                    }
                    overlay_shown_by_game = false;
                }
                active_game = None;
            }
            power_plan = win_sys::get_active_power_plan();
        }

        if per_avg.len() != raw_per.len() {
            per_avg = raw_per;
        } else {
            for (avg, &raw) in per_avg.iter_mut().zip(raw_per.iter()) {
                *avg = CPU_SMOOTH * raw + (1.0 - CPU_SMOOTH) * (*avg);
            }
        }
        let cpu_val = if !per_avg.is_empty() {
            let v = per_avg.iter().sum::<f64>() / per_avg.len() as f64;
            if v > peak_cpu {
                peak_cpu = v;
            }
            Some(v)
        } else {
            None
        };

        let freq_info = win_sys::query_cpu_freq(logical_cores);
        let freq_smooth = freq_info
            .as_ref()
            .map(|f| ema.smooth("freq", f.current_mhz));
        let freq_max = freq_info
            .as_ref()
            .and_then(|f| (f.max_mhz > 0.0).then_some(f.max_mhz));

        let mem_total = sys.total_memory();
        let mem_used = sys.used_memory();
        let mem_avail = sys.available_memory();
        let mem_pct = (mem_total > 0)
            .then(|| ema.smooth("mem_pct", (mem_used as f64 / mem_total as f64) * 100.0));

        let swap_total = sys.total_swap();
        let swap_used = sys.used_swap();
        let swap_pct = if swap_total > 0 {
            Some(ema.smooth("swap_pct", (swap_used as f64 / swap_total as f64) * 100.0))
        } else {
            Some(0.0)
        };

        let procs = sys.processes().len();

        let mut ctx_per_sec = None;
        let mut irq_per_sec = None;
        if let Some((ctx, irq)) = win_sys::query_cpu_ctx_irq(logical_cores) {
            if let Some((p_ctx, p_irq)) = ctx_irq_prev {
                ctx_per_sec = Some(ema.smooth("ctx", ctx.wrapping_sub(p_ctx) as f64 / dt));
                irq_per_sec = Some(ema.smooth("irq", irq.wrapping_sub(p_irq) as f64 / dt));
            }
            ctx_irq_prev = Some((ctx, irq));
        }

        let disk_io = win_sys::query_disk_io();
        let mut disk_read_rate = None;
        let mut disk_write_rate = None;
        if let Some(ref cur) = disk_io {
            if let Some(ref prev) = disk_io_prev {
                let dr = cur.read_bytes.saturating_sub(prev.read_bytes) as f64 / dt;
                let dw = cur.write_bytes.saturating_sub(prev.write_bytes) as f64 / dt;
                disk_read_rate = Some(ema.smooth("dr", dr));
                disk_write_rate = Some(ema.smooth("dw", dw));
            }
            disk_io_prev = Some(cur.clone());
        }

        networks.refresh();
        let mut tot_recv = 0u64;
        let mut tot_sent = 0u64;
        let mut tot_pkts_recv = 0u64;
        let mut tot_pkts_sent = 0u64;
        let mut nic_rates = BTreeMap::new();
        let mut next_nic_prev = HashMap::new();

        for (if_name, data) in networks.list() {
            let rx = data.total_received();
            let tx = data.total_transmitted();
            tot_recv = tot_recv.saturating_add(rx);
            tot_sent = tot_sent.saturating_add(tx);
            tot_pkts_recv = tot_pkts_recv.saturating_add(data.total_packets_received());
            tot_pkts_sent = tot_pkts_sent.saturating_add(data.total_packets_transmitted());

            if let Some(&(p_rx, p_tx)) = nic_prev.get(if_name) {
                let s_dn = ema.smooth(
                    &format!("nic_dn_{}", if_name),
                    rx.saturating_sub(p_rx) as f64 / dt,
                );
                let s_up = ema.smooth(
                    &format!("nic_up_{}", if_name),
                    tx.saturating_sub(p_tx) as f64 / dt,
                );
                nic_rates.insert(if_name.clone(), (s_dn, s_up));
            }
            next_nic_prev.insert(if_name.clone(), (rx, tx));
        }
        nic_prev = next_nic_prev;

        let mut net_down_rate = None;
        let mut net_up_rate = None;
        if let Some((p_rx, p_tx)) = net_prev {
            net_down_rate = Some(ema.smooth("down", tot_recv.saturating_sub(p_rx) as f64 / dt));
            net_up_rate = Some(ema.smooth("up", tot_sent.saturating_sub(p_tx) as f64 / dt));
        }
        net_prev = Some((tot_recv, tot_sent));

        let mut raw_temps = BTreeMap::new();
        let mut raw_fans = BTreeMap::new();
        let mut raw_power = BTreeMap::new();

        components.refresh();
        for comp in components.list() {
            let t = comp.temperature() as f64;
            if t > 0.0 && t < 150.0 {
                raw_temps.insert(comp.label().to_string(), t);
            }
        }

        let hwm = wmi_hwm.query();
        raw_temps.extend(hwm.temps);
        raw_fans.extend(hwm.fans);
        raw_power.extend(hwm.power);

        if best_cpu_temp(&raw_temps).is_none() {
            let sm = win_sys::query_shared_mem_sensors();
            for (k, v) in sm.temps {
                raw_temps.entry(k).or_insert(v);
            }
            for (k, v) in sm.fans {
                raw_fans.entry(k).or_insert(v);
            }
            for (k, v) in sm.power {
                raw_power.entry(k).or_insert(v);
            }
        }

        if best_cpu_temp(&raw_temps).is_none() {
            for (k, v) in wmi_hwm.query_windows_thermal_zone() {
                raw_temps.entry(k).or_insert(v);
            }
        }

        let gpu_s = nvml.query();
        let mut smoothed_gpus = Vec::with_capacity(gpu_s.devices.len());
        let mut gpu_temps = BTreeMap::new();

        for mut g in gpu_s.devices {
            if let Some(t) = g.temp_c {
                let st = ema.smooth(&format!("gpu_t_{}", g.name), t);
                g.temp_c = Some(st);
                gpu_temps.insert(g.name.clone(), st);
                raw_temps.insert(g.name.clone(), st);
            }
            if let Some(u) = g.util_pct {
                g.util_pct = Some(ema.smooth(&format!("gpu_u_{}", g.name), u));
            }
            if let Some(f) = g.fan_pct {
                g.fan_pct = Some(ema.smooth(&format!("gpu_f_{}", g.name), f));
            }
            if let Some(p) = g.power_w {
                g.power_w = Some(ema.smooth(&format!("gpu_p_{}", g.name), p));
            }
            smoothed_gpus.push(g);
        }

        let gpu_load = smoothed_gpus.first().and_then(|g| g.util_pct);
        if let Some(&cur_g) = gpu_temps.values().next() {
            if cur_g > peak_gpu_temp {
                peak_gpu_temp = cur_g;
            }
        }

        let temps: BTreeMap<String, f64> = raw_temps
            .into_iter()
            .map(|(k, v)| (k.clone(), ema.smooth(&format!("temp_{}", k), v)))
            .collect();
        let fans: BTreeMap<String, f64> = raw_fans
            .into_iter()
            .map(|(k, v)| (k.clone(), ema.smooth(&format!("fan_{}", k), v)))
            .collect();
        let power: BTreeMap<String, f64> = raw_power
            .into_iter()
            .map(|(k, v)| (k.clone(), ema.smooth(&format!("pwr_{}", k), v)))
            .collect();

        let battery = win_sys::query_battery();
        let (ping_ms, ping_checked) = *shared.ping_state.lock();

        let cur_gpu_temp = gpu_temps.values().next().copied().unwrap_or(0.0);
        let cur_cpu_temp = best_cpu_temp(&temps).unwrap_or(0.0);
        let cur_vram_used = smoothed_gpus.first().map(|g| g.vram_used).unwrap_or(0);
        if let Some(restored_plan) = gaming.on_telemetry_tick(
            active_game.as_deref(),
            cpu_val.unwrap_or(0.0),
            gpu_load.unwrap_or(0.0),
            cur_gpu_temp,
            cur_cpu_temp,
            cur_vram_used,
        ) {
            power_plan = restored_plan;
        }

        let updated_parts = (tick_count % 5 == 1).then(|| refresh_disk_volumes(&mut disks));
        let updated_nic_info = (tick_count % 5 == 1).then(win_sys::query_active_nics);

        {
            let mut s = snapshot.write();
            s.cpu = cpu_val;
            s.per_cpu = per_avg.clone();
            s.freq_smooth = freq_smooth;
            s.freq_max = freq_max;
            s.mem_total = mem_total;
            s.mem_used = mem_used;
            s.mem_avail = mem_avail;
            s.mem_pct = mem_pct;
            s.swap_total = swap_total;
            s.swap_used = swap_used;
            s.swap_pct = swap_pct;
            s.procs = procs;
            s.top_processes = top_processes;
            s.fullscreen_pids = fullscreen_pids.clone();
            s.ctx_per_sec = ctx_per_sec;
            s.irq_per_sec = irq_per_sec;
            s.disk_io = disk_io;
            s.disk_read_rate = disk_read_rate;
            s.disk_write_rate = disk_write_rate;
            s.net_bytes_recv = tot_recv;
            s.net_bytes_sent = tot_sent;
            s.net_pkts_recv = tot_pkts_recv;
            s.net_pkts_sent = tot_pkts_sent;
            s.net_down_rate = net_down_rate;
            s.net_up_rate = net_up_rate;
            s.ping_ms = ping_ms;
            s.ping_checked = ping_checked;
            s.nic_rates = nic_rates;
            if let Some(p) = updated_parts {
                s.parts = p;
            }
            if let Some(ni) = updated_nic_info {
                s.nic_info = ni;
            }
            s.gpus = smoothed_gpus;
            s.gpu_load = gpu_load;
            s.temps = temps;
            s.gpu_temps = gpu_temps.clone();
            s.fans = fans;
            s.power = power;
            s.battery = battery;
            s.power_plan = power_plan;
            s.peak_cpu = peak_cpu;
            s.peak_gpu_temp = peak_gpu_temp;
            s.active_game = active_game.clone();

            push_hist(&mut s.hist_cpu, cpu_val.unwrap_or(0.0));
            push_hist(&mut s.hist_mem, mem_pct.unwrap_or(0.0));
            push_hist(&mut s.hist_gpu, gpu_load.unwrap_or(0.0));
            push_hist(&mut s.hist_down, net_down_rate.unwrap_or(0.0));
            push_hist(&mut s.hist_up, net_up_rate.unwrap_or(0.0));
            push_hist(&mut s.hist_dr, disk_read_rate.unwrap_or(0.0));
            push_hist(&mut s.hist_dw, disk_write_rate.unwrap_or(0.0));
        }

        let cur_lang = *shared.lang.lock();
        tray.update_tooltip(build_tray_tooltip(
            cur_lang,
            cpu_val,
            mem_pct,
            gpu_temps.values().next().copied(),
            active_game.is_some(),
        ));

        egui_ctx.request_repaint();

        let sleep_ms = if active_game.is_some() {
            GAME_INTERVAL_MS
        } else {
            shared
                .poll_interval_ms
                .load(Ordering::Relaxed)
                .clamp(500, 2000)
        };
        let sleep_end = Instant::now() + Duration::from_millis(sleep_ms);
        while Instant::now() < sleep_end && !shared.stop_flag.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}
