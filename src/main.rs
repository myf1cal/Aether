#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod benchmark;
mod canvas;
mod config;
mod fps;
mod gaming;
mod i18n;
mod icon;
mod overlay;
mod pages;
mod sensors;
mod storage;
mod tray;
mod widgets;
mod win_sys;

use crate::config::{
    blend_color, tr, AppSettings, Lang, Theme, BG, BORDER, CARD, CARD_HOVER, DIM, GREEN, LINE,
    SIDE, SUBTEXT, TEXT, TOOLTIP_BG,
};
use crate::fps::{FpsCounter, FpsSnapshot};
use crate::gaming::GamingService;
use crate::overlay::HudOverlay;
use crate::pages::{
    draw_benchmark, draw_cpu, draw_disk_cleanup_modal, draw_disks, draw_gaming, draw_memory,
    draw_network, draw_overview, draw_processes, draw_sensors, draw_settings, draw_system, PageId,
    PagesState, UiCtx,
};
use crate::sensors::{fmt_up_sec_lang, HardwareSpecs, TelemetryService, TelemetrySnapshot};
use crate::tray::TrayController;
use crate::widgets::{
    attach_dark_tooltip, chip_button, draw_nav_icon, font_bold, font_reg, toggle_switch,
    HeartbeatMonitor, UiAnimState,
};
use eframe::egui;
use egui::{
    Align, Color32, FontData, FontDefinitions, FontFamily, Frame, Layout, Pos2, RichText, Rounding,
    Sense, Stroke, Vec2, ViewportCommand, WindowLevel,
};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::sync::Arc;
use std::time::Duration;

fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let reg_candidates = [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\bahnschrift.ttf",
        r"C:\Windows\Fonts\gothic.ttf",
        r"C:\Windows\Fonts\trebuc.ttf",
        r"C:\Windows\Fonts\verdana.ttf",
    ];
    let bold_candidates = [
        r"C:\Windows\Fonts\segoeuib.ttf",
        r"C:\Windows\Fonts\bahnschrift.ttf",
        r"C:\Windows\Fonts\gothicb.ttf",
        r"C:\Windows\Fonts\trebucbd.ttf",
        r"C:\Windows\Fonts\verdanab.ttf",
    ];

    let mut reg_loaded = false;
    for path in reg_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("aether_reg".into(), FontData::from_owned(bytes));
            reg_loaded = true;
            break;
        }
    }

    let mut bold_loaded = false;
    for path in bold_candidates {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert("aether_bold".into(), FontData::from_owned(bytes));
            bold_loaded = true;
            break;
        }
    }

    let mut sym_loaded = false;
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\seguisym.ttf") {
        fonts
            .font_data
            .insert("segoe_sym".into(), FontData::from_owned(bytes));
        sym_loaded = true;
    }

    if let Some(prop) = fonts.families.get_mut(&FontFamily::Proportional) {
        if sym_loaded {
            prop.insert(0, "segoe_sym".into());
        }
        if reg_loaded {
            prop.insert(0, "aether_reg".into());
        }
    }

    let mut bold_chain: Vec<String> = Vec::new();
    if bold_loaded {
        bold_chain.push("aether_bold".into());
    }
    if reg_loaded {
        bold_chain.push("aether_reg".into());
    }
    if sym_loaded {
        bold_chain.push("segoe_sym".into());
    }
    if let Some(defaults) = fonts.families.get(&FontFamily::Proportional) {
        for f in defaults {
            if !bold_chain.contains(f) {
                bold_chain.push(f.clone());
            }
        }
    }
    fonts
        .families
        .insert(FontFamily::Name("Bold".into()), bold_chain);

    ctx.set_fonts(fonts);
}

fn apply_dark_visuals(ctx: &egui::Context, accent: Color32) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG;
    visuals.window_fill = TOOLTIP_BG;
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.window_rounding = Rounding::same(10.0);
    visuals.extreme_bg_color = BG;
    visuals.faint_bg_color = CARD;
    visuals.override_text_color = Some(TEXT);
    visuals.selection.bg_fill = accent;
    visuals.selection.stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.noninteractive.bg_fill = CARD;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.inactive.bg_fill = LINE;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.hovered.bg_fill = accent;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, accent);
    visuals.widgets.active.bg_fill = accent;
    ctx.set_visuals(visuals);

    let mut style = (*ctx.style()).clone();
    style.spacing.scroll = egui::style::ScrollStyle {
        floating: true,
        bar_width: 6.0,
        handle_min_length: 28.0,
        ..Default::default()
    };
    ctx.set_style(style);
}

struct AetherApp {
    settings: AppSettings,
    current_page: PageId,
    always_on_top: bool,
    hidden_to_tray: bool,
    start_hidden_pending: bool,
    app_hwnd: isize,
    tray: Arc<TrayController>,
    overlay: Arc<HudOverlay>,
    fps: FpsCounter,
    gaming: GamingService,
    telemetry: TelemetryService,
    heartbeat: HeartbeatMonitor,
    anim: UiAnimState,
    pages_state: PagesState,
}

impl AetherApp {
    fn new(
        cc: &eframe::CreationContext<'_>,
        settings: AppSettings,
        start_in_tray_arg: bool,
    ) -> Self {
        setup_fonts(&cc.egui_ctx);
        apply_dark_visuals(&cc.egui_ctx, settings.theme.accent());

        let app_hwnd = cc
            .window_handle()
            .ok()
            .and_then(|wh| match wh.as_raw() {
                RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
                _ => None,
            })
            .unwrap_or(0);

        win_sys::enable_dark_titlebar(app_hwnd);
        win_sys::apply_window_hicon(app_hwnd, settings.theme);

        let tray = Arc::new(TrayController::spawn(
            cc.egui_ctx.clone(),
            app_hwnd,
            settings.theme,
            settings.lang,
            settings.hotkeys_enabled,
        ));

        let gaming = GamingService::new(
            settings.custom_games.clone(),
            settings.custom_game_paths.clone(),
            settings.disabled_games.clone(),
        );
        let fps = FpsCounter::start();

        let telemetry = TelemetryService::start(
            cc.egui_ctx.clone(),
            Arc::clone(&tray),
            gaming.clone(),
            &settings,
        );

        let overlay = Arc::new(HudOverlay::spawn(
            Arc::clone(&telemetry.snapshot),
            fps.clone(),
            settings.lang,
            settings.theme,
            settings.overlay_options(),
        ));
        tray.attach_overlay(Arc::clone(&overlay));
        tray.attach_telemetry(Arc::clone(&telemetry.snapshot));
        telemetry.attach_overlay(Arc::clone(&overlay));

        let mut anim = UiAnimState::default();
        anim.enable_animations = settings.enable_animations;
        anim.init_accent(settings.theme.accent());
        let heartbeat = HeartbeatMonitor::with_mode(settings.pulse_mode);

        Self {
            settings,
            current_page: PageId::Overview,
            always_on_top: false,
            hidden_to_tray: false,
            start_hidden_pending: start_in_tray_arg,
            app_hwnd,
            tray,
            overlay,
            fps,
            gaming,
            telemetry,
            heartbeat,
            anim,
            pages_state: PagesState::default(),
        }
    }

    fn switch_theme(&mut self, ctx: &egui::Context, new_theme: Theme) {
        if self.settings.theme == new_theme {
            return;
        }
        self.settings.theme = new_theme;
        self.settings.save();
        self.anim.on_theme_change(new_theme.accent());
        apply_dark_visuals(ctx, new_theme.accent());
        ctx.send_viewport_cmd(ViewportCommand::Icon(Some(Arc::new(
            icon::create_egui_icon(new_theme),
        ))));
        win_sys::apply_window_hicon(self.app_hwnd, new_theme);
        self.tray.update_theme(new_theme);
        self.overlay.set_theme(new_theme);
    }

    fn set_lang(&mut self, new_lang: Lang) {
        if self.settings.lang == new_lang {
            return;
        }
        self.settings.lang = new_lang;
        self.settings.save();
        self.tray.update_lang(self.settings.lang);
        self.telemetry.set_lang(self.settings.lang);
        self.overlay.set_lang(self.settings.lang);
        self.anim.on_lang_change();
    }

    fn reset_settings(&mut self) {
        self.settings = AppSettings {
            lang: self.settings.lang,
            theme: self.settings.theme,
            custom_games: self.settings.custom_games.clone(),
            custom_game_paths: self.settings.custom_game_paths.clone(),
            disabled_games: self.settings.disabled_games.clone(),
            ..AppSettings::default()
        };
        self.settings.save();
        self.anim.enable_animations = self.settings.enable_animations;
        self.telemetry
            .set_auto_game_mode(self.settings.auto_game_mode);
        self.telemetry
            .set_poll_interval_ms(self.settings.poll_interval_ms);
        self.telemetry
            .set_ping_enabled(self.settings.enable_ping_monitor);
        self.telemetry
            .set_overlay_auto_in_game(self.settings.overlay_auto_in_game);
        self.tray.set_hotkeys_enabled(self.settings.hotkeys_enabled);
        self.overlay.set_options(self.settings.overlay_options());
    }

    fn show_page(&mut self, page: PageId) {
        if self.current_page == page {
            return;
        }
        self.current_page = page;
        self.anim.on_page_change();
    }

    fn hide_to_tray(&mut self, ctx: &egui::Context) {
        self.hidden_to_tray = true;
        self.tray.set_window_hidden(true);
        win_sys::hide_window(self.app_hwnd);
        ctx.send_viewport_cmd(ViewportCommand::Visible(false));
    }

    fn draw_sidebar(
        &mut self,
        ctx: &egui::Context,
        snap: &TelemetrySnapshot,
        lang: Lang,
        accent: Color32,
    ) {
        egui::SidePanel::left("aether_sidebar")
            .resizable(false)
            .exact_width(226.0)
            .frame(
                Frame::none()
                    .fill(SIDE)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .inner_margin(egui::Margin::symmetric(14.0, 16.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Aether").font(font_bold(24.0)).color(TEXT));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let (r, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                        let dot_col = if snap.active_game.is_some() {
                            GREEN
                        } else {
                            accent
                        };
                        ui.painter().circle_filled(r.center(), 4.0, dot_col);
                    });
                });

                ui.add_space(6.0);
                if let Some(new_mode) = self.heartbeat.update_and_paint(ui, accent, lang) {
                    self.settings.pulse_mode = new_mode;
                    self.settings.save();
                }
                ui.add_space(2.0);

                let gm_text = match snap.active_game {
                    Some(ref game) => format!("● {} · {}", tr(lang, "game_mode_active"), game),
                    None => " ".to_string(),
                };
                ui.label(RichText::new(gm_text).font(font_bold(10.5)).color(GREEN));
                ui.add_space(6.0);

                let l_fade = self.anim.lang_fade(0.0, 180.0);
                let side_dim = blend_color(SIDE, DIM, l_fade);

                let (sep_r, _) =
                    ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
                ui.painter().rect_filled(sep_r, Rounding::ZERO, BORDER);
                ui.add_space(10.0);

                for (idx, page) in PageId::ALL.iter().copied().enumerate() {
                    let is_active = self.current_page == page;
                    let nav_fade = self.anim.lang_fade(idx as f32 * 22.0, 180.0);
                    let w = ui.available_width();
                    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 31.0), Sense::click());

                    let bg = if is_active {
                        blend_color(CARD, accent, 0.14)
                    } else if resp.hovered() {
                        CARD_HOVER
                    } else {
                        Color32::TRANSPARENT
                    };
                    if bg != Color32::TRANSPARENT {
                        let stroke = if is_active {
                            Stroke::new(1.0_f32, blend_color(BORDER, accent, 0.42))
                        } else {
                            Stroke::NONE
                        };
                        ui.painter().rect(rect, Rounding::same(10.0), bg, stroke);
                    }

                    if is_active {
                        let bar = egui::Rect::from_center_size(
                            Pos2::new(rect.left() + 3.0, rect.center().y),
                            Vec2::new(3.0, 16.0),
                        );
                        ui.painter().rect_filled(bar, Rounding::same(2.0), accent);
                    }

                    let start_c = if is_active { CARD } else { SIDE };
                    let target_c = if is_active || resp.hovered() {
                        TEXT
                    } else {
                        SUBTEXT
                    };
                    let fg = blend_color(start_c, target_c, nav_fade);
                    let icon_col = if is_active { accent } else { fg };

                    draw_nav_icon(
                        ui.painter(),
                        Pos2::new(rect.left() + 20.0, rect.center().y),
                        page,
                        icon_col,
                    );

                    let label = tr(lang, page.key()).to_string();
                    let g = ui.painter().layout_no_wrap(
                        label,
                        if is_active {
                            font_bold(13.0)
                        } else {
                            font_reg(13.0)
                        },
                        fg,
                    );
                    let pos = Pos2::new(rect.left() + 36.0, rect.center().y - g.size().y * 0.5);
                    ui.painter().galley(pos, g, fg);

                    if resp.clicked() {
                        self.show_page(page);
                    }
                    ui.add_space(2.5);
                }

                ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                    ui.label(
                        RichText::new(format!(
                            "{}: {}",
                            tr(lang, "uptime"),
                            fmt_up_sec_lang(win_sys::system_uptime_secs(), lang)
                        ))
                        .font(font_reg(11.0))
                        .color(DIM),
                    );
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        ui.add_space(4.0);
                        if toggle_switch(
                            ui,
                            &mut self.always_on_top,
                            accent,
                            tr(lang, "always_on_top"),
                            side_dim,
                        ) {
                            let level = if self.always_on_top {
                                WindowLevel::AlwaysOnTop
                            } else {
                                WindowLevel::Normal
                            };
                            ctx.send_viewport_cmd(ViewportCommand::WindowLevel(level));
                        }
                    });
                    ui.add_space(6.0);
                    let ov_on = self.overlay.is_visible();
                    let ov_lbl = format!(
                        "{}  ·  {}",
                        tr(lang, "mini_hud"),
                        if ov_on {
                            tr(lang, "hud_on_badge")
                        } else {
                            tr(lang, "hud_off_badge")
                        }
                    );
                    let ov_resp =
                        chip_button(ui, &ov_lbl, ov_on, if ov_on { GREEN } else { accent });
                    let ov_clicked = ov_resp.clicked();
                    attach_dark_tooltip(ov_resp, tr(lang, "hud_tip"));
                    if ov_clicked {
                        self.overlay.toggle();
                    }
                });
            });
    }

    fn draw_active_page(
        &mut self,
        ctx: &egui::Context,
        ui: &mut egui::Ui,
        snap: &TelemetrySnapshot,
        specs: &HardwareSpecs,
        fps_snap: FpsSnapshot,
        accent: Color32,
    ) {
        let mut settings_act = None;
        {
            let mut uictx = UiCtx {
                lang: self.settings.lang,
                accent,
                anim: &mut self.anim,
            };
            match self.current_page {
                PageId::Overview => {
                    draw_overview(ui, snap, &mut self.pages_state, &self.settings, &mut uictx);
                }
                PageId::Cpu => {
                    draw_cpu(ui, snap, specs, self.settings.show_core_heatmap, &mut uictx);
                }
                PageId::Memory => draw_memory(ui, snap, &mut uictx),
                PageId::Disks => draw_disks(ui, snap, specs, &mut self.pages_state, &mut uictx),
                PageId::Network => draw_network(
                    ui,
                    snap,
                    specs,
                    self.settings.enable_ping_monitor,
                    &mut uictx,
                ),
                PageId::Processes => draw_processes(ui, snap, &mut self.pages_state, &mut uictx),
                PageId::Gaming => {
                    if let Some(plan) = draw_gaming(
                        ui,
                        snap,
                        fps_snap,
                        &mut self.pages_state,
                        &self.gaming,
                        &mut self.settings,
                        &mut uictx,
                    ) {
                        self.telemetry.set_power_plan_cached(plan);
                    }
                }
                PageId::Sensors => draw_sensors(ui, snap, &mut uictx),
                PageId::Benchmark => draw_benchmark(ui, &mut self.pages_state, specs, &mut uictx),
                PageId::System => draw_system(
                    ui,
                    snap,
                    &mut self.pages_state,
                    specs,
                    &self.telemetry,
                    &mut uictx,
                ),
                PageId::Settings => {
                    settings_act = Some(draw_settings(
                        ui,
                        &mut self.pages_state,
                        &mut self.settings,
                        &self.telemetry,
                        &self.tray,
                        &self.overlay,
                        &mut uictx,
                    ));
                }
            }
        }

        if let Some(act) = settings_act {
            if let Some(new_l) = act.new_lang {
                self.set_lang(new_l);
            }
            if let Some(new_t) = act.new_theme {
                self.switch_theme(ctx, new_t);
            }
            if act.reset {
                self.reset_settings();
            }
        }
    }
}

impl eframe::App for AetherApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.start_hidden_pending {
            self.start_hidden_pending = false;
            self.hide_to_tray(ctx);
            return;
        }

        if ctx.input(|i| i.viewport().close_requested())
            && !self.tray.is_quit_requested()
            && self.settings.minimize_to_tray
        {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.hide_to_tray(ctx);
            return;
        }

        if self.tray.take_show_requested() {
            self.hidden_to_tray = false;
            self.tray.set_window_hidden(false);
            win_sys::apply_window_hicon(self.app_hwnd, self.settings.theme);
        }

        if self.tray.take_toggle_win_requested() && !self.hidden_to_tray {
            self.hide_to_tray(ctx);
            return;
        }

        if self.hidden_to_tray {
            return;
        }

        self.anim.any_animating = false;

        let snap = self.telemetry.snapshot.read().clone();
        let specs = self.telemetry.specs.read().clone();
        let fps_snap = self.fps.snapshot();
        self.heartbeat
            .set_telemetry(snap.cpu, &snap.per_cpu, snap.active_game.is_some());

        let lang = self.settings.lang;
        let accent = self.anim.current_accent();

        self.draw_sidebar(ctx, &snap, lang, accent);

        egui::CentralPanel::default()
            .frame(
                Frame::none()
                    .fill(BG)
                    .inner_margin(egui::Margin::symmetric(20.0, 16.0)),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        self.draw_active_page(ctx, ui, &snap, &specs, fps_snap, accent);
                        ui.add_space(14.0);
                    });
            });

        draw_disk_cleanup_modal(ctx, &mut self.pages_state, lang, accent);

        let wait_ms = if self.anim.any_animating { 16 } else { 33 };
        ctx.request_repaint_after(Duration::from_millis(wait_ms));
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.pages_state
            .space_cancel
            .store(true, std::sync::atomic::Ordering::SeqCst);
        self.overlay.shutdown();
        self.fps.stop();
        self.telemetry.stop();
        self.gaming.flush_on_exit();
        self.tray.shutdown();
    }
}

fn main() -> eframe::Result<()> {
    let start_in_tray_arg = std::env::args().any(|a| a == "--tray");
    let settings = AppSettings::load();
    let app_icon = icon::create_egui_icon(settings.theme);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Aether")
            .with_inner_size([1020.0, 700.0])
            .with_min_inner_size([860.0, 580.0])
            .with_icon(app_icon),
        ..Default::default()
    };

    eframe::run_native(
        "Aether",
        options,
        Box::new(move |cc| Ok(Box::new(AetherApp::new(cc, settings, start_in_tray_arg)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::benchmark::{analyze_bench_history, BenchEntry};
    use crate::config::{
        fmt_freq_ghz, fmt_freq_mhz, fmt_pts, fmt_runs_count, fmt_thread_label, fmt_threads_count,
        Lang, Theme,
    };
    use crate::sensors::{fmt_f64_commas_2, fmt_u64_commas, fmt_up_sec_lang, hb_lang, hr_lang};

    #[test]
    fn test_localized_formatters_and_plurals() {
        assert_eq!(fmt_threads_count(Lang::EN, 1), "1 thread");
        assert_eq!(fmt_threads_count(Lang::EN, 16), "16 threads");
        assert_eq!(fmt_threads_count(Lang::RU, 1), "1 поток");
        assert_eq!(fmt_threads_count(Lang::RU, 2), "2 потока");
        assert_eq!(fmt_threads_count(Lang::RU, 16), "16 потоков");
        assert_eq!(fmt_thread_label(Lang::EN, 0), "Thread  1");
        assert_eq!(fmt_thread_label(Lang::RU, 0), "Поток  1");
        assert_eq!(fmt_runs_count(Lang::RU, 1), "по 1 прогону");
        assert_eq!(fmt_runs_count(Lang::RU, 4), "по 4 прогонам");
        assert_eq!(fmt_freq_ghz(3800.0, Lang::RU), "3.80 ГГц");
        assert_eq!(fmt_freq_mhz(3200.0, Lang::RU), "3200 МГц");
        assert_eq!(fmt_pts(11717, Lang::RU), "11,717 б.");
        assert_eq!(fmt_pts(11717, Lang::EN), "11,717 pts");
        assert_eq!(hb_lang(512.0, Lang::RU), "512 Б");
        assert_eq!(hb_lang(1024.0 * 1024.0 * 2.5, Lang::RU), "2.50 МБ");
        assert_eq!(hr_lang(Some(2048.0), Lang::RU), "2.00 КБ/с");
        assert_eq!(fmt_up_sec_lang(90061, Lang::RU), "1д 1ч 01м 01с");
        assert_eq!(fmt_up_sec_lang(90061, Lang::EN), "1d 1h 01m 01s");
        assert_eq!(fmt_u64_commas(1234567), "1,234,567");
        assert_eq!(fmt_f64_commas_2(12345.678), "12,345.68");

        let hist = vec![BenchEntry {
            date: "2026-12-30 15:00".into(),
            overall: 4000,
            cpu: 4200,
            cpu_detail: "500.0 kOps/s (16T)".into(),
            cpu_kops: Some(500.0),
            ram: 3800,
            ram_detail: "23.00 GB/s".into(),
            ram_gbs: Some(23.0),
            disk: 3000,
            disk_detail: "R: 1500 MB/s · W: 1200 MB/s".into(),
            disk_read: Some(1500.0),
            disk_write: Some(1200.0),
            gpu: 4500,
            gpu_detail: "360 FPS (OpenGL)".into(),
            gpu_fps: Some(360.0),
            hardware: "Test HW".into(),
        }];
        let stats = analyze_bench_history(&hist).expect("stats");
        assert_eq!(stats.count, 1);
    }

    #[test]
    fn test_icon_generation_and_win32_hicon() {
        for theme in Theme::ALL {
            let rgba = icon::render_app_icon_rgba(theme, 64);
            assert_eq!(rgba.len(), 64 * 64 * 4);
            assert!(rgba.iter().any(|&b| b > 0));
            #[cfg(windows)]
            {
                let h = icon::create_win32_hicon(theme, 32).expect("HICON creation");
                unsafe {
                    let _ = windows::Win32::UI::WindowsAndMessaging::DestroyIcon(h);
                }
            }
        }
    }

    #[test]
    fn test_live_windows_sensors_dxgi_fps_and_games() {
        let nvml = win_sys::NvmlClient::new();
        let gpu = nvml.query();
        let primary = gpu.devices.first().map(|d| (d.name.clone(), d.vram_total));
        let specs = sensors::collect_static_specs(primary);
        let plan = win_sys::get_active_power_plan();
        let sm_sens = win_sys::query_shared_mem_sensors();
        let _wmi_init = win_sys::WmiHwmClient::new();
        let pdisks = win_sys::WmiHwmClient::query_physical_disks();
        let games = win_sys::discover_pc_games();
        let fs_pids = win_sys::get_fullscreen_window_pids();
        println!("CPU: {}", specs.cpu_model);
        println!("GPUs: {:?}", gpu.devices);
        println!("Power plan: {:?}", plan);
        println!("Physical disks: {:?}", pdisks);
        println!(
            "Shared-mem sensors (HWiNFO/Afterburner/CoreTemp): {} temps",
            sm_sens.temps.len()
        );
        println!("Discovered PC games: {}", games.len());
        for g in games.iter().take(10) {
            let icon_ok = win_sys::extract_exe_icon_rgba(&g.exe_path)
                .map(|(w, h, px)| format!("{}x{} ({}B)", w, h, px.len()))
                .unwrap_or_else(|| "none".into());
            println!(
                "  - {} [{}] ({:?}) icon={}",
                g.title, g.exe_name, g.source, icon_ok
            );
        }
        println!("Fullscreen PIDs right now: {:?}", fs_pids);

        let fps = fps::FpsCounter::start();
        fps.set_active(true);
        std::thread::sleep(Duration::from_millis(350));
        let fsnap = fps.snapshot();
        println!("DXGI FPS counter live check: {:?}", fsnap);
        fps.stop();

        assert!(!specs.cpu_model.is_empty());
        assert!(specs.ram_total > 0);

        let gs = gaming::GamingService::new(
            vec!["MyGame".into()],
            std::collections::BTreeMap::new(),
            vec![],
        );
        assert_eq!(gs.snapshot().custom_games, vec!["mygame.exe"]);
        let (added, _) = gs.add_custom_game("Stalcraft", None).unwrap();
        assert!(added.contains(&"stalcraft.exe".to_string()));
        let disabled = gs.set_game_enabled("stalcraft.exe", false);
        assert!(disabled.contains(&"stalcraft.exe".to_string()));
        let reenabled = gs.set_game_enabled("stalcraft.exe", true);
        assert!(!reenabled.contains(&"stalcraft.exe".to_string()));
    }
}
