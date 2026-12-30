use crate::win_sys::{self, DiscoveredGame, GameSource, PowerPlan};
use parking_lot::Mutex;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug, Clone)]
pub struct LiveGameSession {
    pub game: String,
    pub started_instant: Instant,
    pub samples: u64,
    pub sum_cpu: f64,
    pub peak_cpu: f64,
    pub sum_gpu: f64,
    pub peak_gpu: f64,
    pub peak_gpu_temp: f64,
    pub peak_cpu_temp: f64,
    pub peak_vram_bytes: u64,
    pub turbo_used: bool,
}

impl LiveGameSession {
    pub fn start(game: String, turbo_used: bool) -> Self {
        Self {
            game,
            started_instant: Instant::now(),
            samples: 0,
            sum_cpu: 0.0,
            peak_cpu: 0.0,
            sum_gpu: 0.0,
            peak_gpu: 0.0,
            peak_gpu_temp: 0.0,
            peak_cpu_temp: 0.0,
            peak_vram_bytes: 0,
            turbo_used,
        }
    }

    pub fn record(
        &mut self,
        cpu: f64,
        gpu: f64,
        gpu_temp: f64,
        cpu_temp: f64,
        vram_used: u64,
        turbo_active: bool,
    ) {
        self.samples += 1;
        self.sum_cpu += cpu;
        if cpu > self.peak_cpu {
            self.peak_cpu = cpu;
        }
        self.sum_gpu += gpu;
        if gpu > self.peak_gpu {
            self.peak_gpu = gpu;
        }
        if gpu_temp > self.peak_gpu_temp {
            self.peak_gpu_temp = gpu_temp;
        }
        if cpu_temp > self.peak_cpu_temp {
            self.peak_cpu_temp = cpu_temp;
        }
        if vram_used > self.peak_vram_bytes {
            self.peak_vram_bytes = vram_used;
        }
        if turbo_active {
            self.turbo_used = true;
        }
    }

    pub fn duration_secs(&self) -> u64 {
        self.started_instant.elapsed().as_secs()
    }

    pub fn avg_cpu(&self) -> f64 {
        if self.samples > 0 {
            self.sum_cpu / self.samples as f64
        } else {
            0.0
        }
    }

    pub fn avg_gpu(&self) -> f64 {
        if self.samples > 0 {
            self.sum_gpu / self.samples as f64
        } else {
            0.0
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct TurboState {
    pub active: bool,
    pub previous_plan: Option<PowerPlan>,
    pub freed_ram_bytes: u64,
    pub dns_flushed: bool,
}

#[derive(Debug, Clone)]
pub struct GameLibraryItem {
    pub title: String,
    pub exe_name: String,
    pub exe_path: String,
    pub source: GameSource,
    pub enabled: bool,
    pub removable: bool,
}

#[derive(Debug, Clone)]
pub struct GamingSnapshot {
    pub turbo: TurboState,
    pub live_session: Option<LiveGameSession>,
    pub custom_games: Vec<String>,
    pub custom_game_paths: BTreeMap<String, String>,
    pub disabled_games: Vec<String>,
    pub discovered_games: Vec<DiscoveredGame>,
    pub scanning: bool,
}

impl GamingSnapshot {
    /// Unified deduplicated library combining auto-discovered PC games and user custom entries.
    pub fn library_items(&self) -> Vec<GameLibraryItem> {
        let mut by_exe: HashMap<String, GameLibraryItem> = HashMap::new();

        for g in &self.discovered_games {
            let enabled = !self.disabled_games.iter().any(|d| d == &g.exe_name);
            by_exe.insert(
                g.exe_name.clone(),
                GameLibraryItem {
                    title: g.title.clone(),
                    exe_name: g.exe_name.clone(),
                    exe_path: g.exe_path.clone(),
                    source: g.source,
                    enabled,
                    removable: false,
                },
            );
        }

        for cg in &self.custom_games {
            if let Some(existing) = by_exe.get_mut(cg) {
                if existing.exe_path.is_empty() {
                    if let Some(p) = self.custom_game_paths.get(cg) {
                        existing.exe_path = p.clone();
                    }
                }
                continue;
            }
            let exe_path = self.custom_game_paths.get(cg).cloned().unwrap_or_default();
            let title = Path::new(cg)
                .file_stem()
                .map(|s| {
                    let st = s.to_string_lossy().replace(['_', '-'], " ");
                    let mut chars = st.chars();
                    match chars.next() {
                        Some(f) => f.to_uppercase().collect::<String>() + chars.as_str(),
                        None => cg.clone(),
                    }
                })
                .unwrap_or_else(|| cg.clone());
            let enabled = !self.disabled_games.iter().any(|d| d == cg);
            by_exe.insert(
                cg.clone(),
                GameLibraryItem {
                    title,
                    exe_name: cg.clone(),
                    exe_path,
                    source: GameSource::Custom,
                    enabled,
                    removable: true,
                },
            );
        }

        let mut list: Vec<GameLibraryItem> = by_exe.into_values().collect();
        list.sort_by_key(|a| a.title.to_lowercase());
        list
    }
}

pub struct GamingService {
    inner: Arc<Mutex<GamingSnapshot>>,
}

impl Clone for GamingService {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

fn normalize_exe_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let fname = Path::new(trimmed)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| trimmed.to_string());
    let mut cleaned = fname.trim().to_lowercase();
    if !cleaned.is_empty() && !cleaned.ends_with(".exe") {
        cleaned.push_str(".exe");
    }
    cleaned
}

impl GamingService {
    pub fn new(
        custom_games: Vec<String>,
        custom_game_paths: BTreeMap<String, String>,
        disabled_games: Vec<String>,
    ) -> Self {
        let mut norm_custom: Vec<String> = custom_games
            .into_iter()
            .map(|s| normalize_exe_name(&s))
            .filter(|s| !s.is_empty())
            .collect();
        norm_custom.sort();
        norm_custom.dedup();

        let mut norm_disabled: Vec<String> = disabled_games
            .into_iter()
            .map(|s| normalize_exe_name(&s))
            .filter(|s| !s.is_empty())
            .collect();
        norm_disabled.sort();
        norm_disabled.dedup();

        let svc = Self {
            inner: Arc::new(Mutex::new(GamingSnapshot {
                turbo: TurboState::default(),
                live_session: None,
                custom_games: norm_custom,
                custom_game_paths,
                disabled_games: norm_disabled,
                discovered_games: Vec::new(),
                scanning: true,
            })),
        };
        svc.rescan_games(None);
        svc
    }

    pub fn rescan_games(&self, egui_ctx: Option<egui::Context>) {
        {
            let mut guard = self.inner.lock();
            guard.scanning = true;
        }
        let inner = Arc::clone(&self.inner);
        std::thread::Builder::new()
            .name("aether-game-scan".into())
            .spawn(move || {
                let found = win_sys::discover_pc_games();
                {
                    let mut guard = inner.lock();
                    guard.discovered_games = found;
                    guard.scanning = false;
                }
                if let Some(ctx) = egui_ctx {
                    ctx.request_repaint();
                }
            })
            .ok();
    }

    pub fn snapshot(&self) -> GamingSnapshot {
        self.inner.lock().clone()
    }

    pub fn detection_lists(&self) -> (Vec<String>, Vec<DiscoveredGame>, Vec<String>) {
        let guard = self.inner.lock();
        (
            guard.custom_games.clone(),
            guard.discovered_games.clone(),
            guard.disabled_games.clone(),
        )
    }

    pub fn add_custom_game(
        &self,
        raw: &str,
        exe_path_opt: Option<&str>,
    ) -> Option<(Vec<String>, BTreeMap<String, String>)> {
        let trimmed = raw.trim();
        let inferred_path = if exe_path_opt.is_some() {
            exe_path_opt.map(|s| s.to_string())
        } else if (trimmed.contains('\\') || trimmed.contains('/')) && Path::new(trimmed).is_file()
        {
            Some(trimmed.to_string())
        } else {
            None
        };

        let cleaned = normalize_exe_name(trimmed);
        if cleaned.is_empty() {
            return None;
        }
        let mut guard = self.inner.lock();
        let mut changed = false;
        if !guard.custom_games.contains(&cleaned) {
            guard.custom_games.push(cleaned.clone());
            guard.custom_games.sort();
            changed = true;
        }
        if let Some(p) = inferred_path {
            if !p.is_empty() {
                guard.custom_game_paths.insert(cleaned.clone(), p);
                changed = true;
            }
        }
        // Re-enable if user explicitly adds it
        if guard.disabled_games.iter().any(|d| d == &cleaned) {
            guard.disabled_games.retain(|d| d != &cleaned);
            changed = true;
        }
        if changed {
            Some((guard.custom_games.clone(), guard.custom_game_paths.clone()))
        } else {
            None
        }
    }

    pub fn remove_custom_game(&self, name: &str) -> (Vec<String>, BTreeMap<String, String>) {
        let key = normalize_exe_name(name);
        let mut guard = self.inner.lock();
        guard.custom_games.retain(|g| g != &key);
        guard.custom_game_paths.remove(&key);
        guard.disabled_games.retain(|d| d != &key);
        (guard.custom_games.clone(), guard.custom_game_paths.clone())
    }

    pub fn set_game_enabled(&self, exe_name: &str, enabled: bool) -> Vec<String> {
        let key = normalize_exe_name(exe_name);
        let mut guard = self.inner.lock();
        if enabled {
            guard.disabled_games.retain(|d| d != &key);
        } else if !key.is_empty() && !guard.disabled_games.contains(&key) {
            guard.disabled_games.push(key);
            guard.disabled_games.sort();
        }
        guard.disabled_games.clone()
    }

    pub fn activate_turbo(&self) -> PowerPlan {
        let prev = win_sys::get_active_power_plan();
        let freed = win_sys::empty_all_working_sets();
        let dns_ok = win_sys::flush_dns_cache();
        let _ = win_sys::set_power_plan(PowerPlan::HighPerformance);
        let active_plan = win_sys::get_active_power_plan();

        let mut guard = self.inner.lock();
        if !guard.turbo.active {
            guard.turbo.previous_plan = Some(prev);
        }
        guard.turbo.active = true;
        guard.turbo.freed_ram_bytes = freed;
        guard.turbo.dns_flushed = dns_ok;
        if let Some(ref mut live) = guard.live_session {
            live.turbo_used = true;
        }
        active_plan
    }

    pub fn deactivate_turbo(&self) -> PowerPlan {
        let prev_to_restore = {
            let mut guard = self.inner.lock();
            guard.turbo.active = false;
            guard.turbo.previous_plan.take()
        };

        if let Some(prev) = prev_to_restore {
            if prev != PowerPlan::Custom {
                let _ = win_sys::set_power_plan(prev);
            }
        }
        win_sys::get_active_power_plan()
    }

    /// Called every telemetry tick. Tracks live active game stats and auto-restores
    /// the Windows power plan after a game closes if Turbo Boost was active.
    pub fn on_telemetry_tick(
        &self,
        active_game: Option<&str>,
        cpu: f64,
        gpu: f64,
        gpu_temp: f64,
        cpu_temp: f64,
        vram_used: u64,
    ) -> Option<PowerPlan> {
        let mut plan_to_restore: Option<PowerPlan> = None;

        {
            let mut guard = self.inner.lock();
            let turbo_on = guard.turbo.active;

            match active_game {
                Some(game_name) => {
                    let switching = guard
                        .live_session
                        .as_ref()
                        .map(|s| s.game != game_name)
                        .unwrap_or(true);

                    if switching {
                        guard.live_session =
                            Some(LiveGameSession::start(game_name.to_string(), turbo_on));
                    }

                    if let Some(ref mut live) = guard.live_session {
                        live.record(cpu, gpu, gpu_temp, cpu_temp, vram_used, turbo_on);
                    }
                }
                None => {
                    if guard.live_session.take().is_some() && guard.turbo.active {
                        guard.turbo.active = false;
                        plan_to_restore = guard.turbo.previous_plan.take();
                    }
                }
            }
        }

        if let Some(prev) = plan_to_restore {
            if prev != PowerPlan::Custom {
                let _ = win_sys::set_power_plan(prev);
            }
            return Some(win_sys::get_active_power_plan());
        }
        None
    }

    pub fn flush_on_exit(&self) {
        let plan_to_restore = {
            let mut guard = self.inner.lock();
            guard.live_session = None;
            if guard.turbo.active {
                guard.turbo.active = false;
                guard.turbo.previous_plan.take()
            } else {
                None
            }
        };

        if let Some(prev) = plan_to_restore {
            if prev != PowerPlan::Custom {
                let _ = win_sys::set_power_plan(prev);
            }
        }
    }
}
