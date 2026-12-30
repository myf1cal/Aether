use super::{PagesState, SettingsActions, UiCtx};
use crate::config::{
    blend_color, tr, AppSettings, HomeViewMode, Lang, OverlayCorner, OverlaySize, Theme, BG,
    BORDER, CARD, CARD_HOVER, CRIT, GREEN, SUBTEXT, TEXT,
};
use crate::overlay::HudOverlay;
use crate::sensors::TelemetryService;
use crate::tray::TrayController;
use crate::widgets::{
    card_frame, chip_button, font_bold, font_reg, section_header, styled_button, toggle_switch,
    ButtonStyle,
};
use crate::win_sys;
use egui::{Pos2, RichText, Rounding, Sense, Stroke, Ui, Vec2};
use std::time::{Duration, Instant};

pub fn draw_settings(
    ui: &mut Ui,
    state: &mut PagesState,
    settings: &mut AppSettings,
    telemetry: &TelemetryService,
    tray: &TrayController,
    overlay: &HudOverlay,
    uictx: &mut UiCtx<'_>,
) -> SettingsActions {
    let mut actions = SettingsActions::default();

    draw_appearance_card(ui, settings, uictx, &mut actions);
    ui.add_space(8.0);
    draw_overlay_card(ui, settings, telemetry, overlay, uictx);
    ui.add_space(8.0);
    draw_behavior_card(ui, state, settings, telemetry, tray, uictx);
    ui.add_space(8.0);
    draw_telemetry_card(ui, state, settings, telemetry, uictx, &mut actions);

    actions
}

fn draw_appearance_card(
    ui: &mut Ui,
    settings: &mut AppSettings,
    uictx: &mut UiCtx<'_>,
    actions: &mut SettingsActions,
) {
    let lang = uictx.lang;
    let accent = uictx.accent;
    section_header(ui, tr(lang, "settings_ui_sec"), uictx.anim, 0);

    card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 10.0;

        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(tr(lang, "lang_label"))
                    .font(font_reg(12.0))
                    .color(SUBTEXT),
            );
            ui.add_space(6.0);
            for l in [Lang::EN, Lang::RU] {
                if chip_button(ui, l.label(), settings.lang == l, accent).clicked()
                    && settings.lang != l
                {
                    actions.new_lang = Some(l);
                }
            }
        });

        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(tr(lang, "theme_label"))
                    .font(font_reg(12.0))
                    .color(SUBTEXT),
            );
            ui.add_space(6.0);
            for &t in &Theme::ALL {
                if theme_chip(ui, tr(lang, t.name_key()), t, settings.theme == t) {
                    actions.new_theme = Some(t);
                }
            }
        });

        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(tr(lang, "set_home_mode_label"))
                    .font(font_reg(12.0))
                    .color(SUBTEXT),
            );
            ui.add_space(6.0);
            for (mode, key) in [
                (HomeViewMode::Standard, "home_mode_standard"),
                (HomeViewMode::New, "home_mode_new"),
            ] {
                if chip_button(ui, tr(lang, key), settings.home_view_mode == mode, accent).clicked()
                {
                    settings.home_view_mode = mode;
                    changed = true;
                }
            }
        });

        changed |= toggle_switch(
            ui,
            &mut settings.show_mood_banner,
            accent,
            tr(lang, "set_mood_banner"),
            TEXT,
        );
        changed |= toggle_switch(
            ui,
            &mut settings.show_core_heatmap,
            accent,
            tr(lang, "set_core_heatmap"),
            TEXT,
        );
        if toggle_switch(
            ui,
            &mut settings.enable_animations,
            accent,
            tr(lang, "set_animations"),
            TEXT,
        ) {
            uictx.anim.enable_animations = settings.enable_animations;
            changed = true;
        }
        if changed {
            settings.save();
        }
    });
}

fn theme_chip(ui: &mut Ui, label: &str, theme: Theme, is_cur: bool) -> bool {
    let t_col = theme.accent();
    let g = ui
        .painter()
        .layout_no_wrap(label.to_string(), font_bold(11.5), TEXT);
    let sz = Vec2::new(g.size().x + 34.0, 30.0);
    let (rect, resp) = ui.allocate_exact_size(sz, Sense::click());
    let (bg, border, fg) = if is_cur {
        (
            blend_color(CARD, t_col, 0.22),
            blend_color(BORDER, t_col, 0.72),
            TEXT,
        )
    } else if resp.hovered() {
        (CARD_HOVER, BORDER, TEXT)
    } else {
        (blend_color(CARD, BG, 0.25), BORDER, SUBTEXT)
    };
    ui.painter()
        .rect(rect, Rounding::same(9.0), bg, Stroke::new(1.0_f32, border));
    ui.painter()
        .circle_filled(Pos2::new(rect.left() + 14.0, rect.center().y), 5.0, t_col);
    ui.painter().galley(
        Pos2::new(rect.left() + 25.0, rect.center().y - g.size().y * 0.5),
        g,
        fg,
    );
    resp.clicked() && !is_cur
}

fn draw_overlay_card(
    ui: &mut Ui,
    settings: &mut AppSettings,
    telemetry: &TelemetryService,
    overlay: &HudOverlay,
    uictx: &mut UiCtx<'_>,
) {
    let lang = uictx.lang;
    let accent = uictx.accent;
    section_header(ui, tr(lang, "settings_overlay_sec"), uictx.anim, 1);

    card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 9.0;

        let mut ov_vis = overlay.is_visible();
        if toggle_switch(ui, &mut ov_vis, GREEN, tr(lang, "set_overlay_toggle"), TEXT) {
            overlay.set_visible(ov_vis);
        }

        let mut ov_changed = false;

        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(tr(lang, "set_ov_size_label"))
                    .font(font_reg(12.0))
                    .color(SUBTEXT),
            );
            ui.add_space(6.0);
            for (sz, key) in [
                (OverlaySize::Compact, "ov_size_compact"),
                (OverlaySize::Normal, "ov_size_normal"),
                (OverlaySize::Large, "ov_size_large"),
            ] {
                if chip_button(ui, tr(lang, key), settings.overlay_size == sz, accent).clicked() {
                    settings.overlay_size = sz;
                    ov_changed = true;
                }
            }
        });

        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(tr(lang, "set_ov_corner_label"))
                    .font(font_reg(12.0))
                    .color(SUBTEXT),
            );
            ui.add_space(6.0);
            for (corner, key) in [
                (OverlayCorner::TopLeft, "ov_corner_tl"),
                (OverlayCorner::TopRight, "ov_corner_tr"),
                (OverlayCorner::BottomLeft, "ov_corner_bl"),
                (OverlayCorner::BottomRight, "ov_corner_br"),
            ] {
                if chip_button(ui, tr(lang, key), settings.overlay_corner == corner, accent)
                    .clicked()
                {
                    settings.overlay_corner = corner;
                    ov_changed = true;
                }
            }
        });

        ov_changed |= toggle_switch(
            ui,
            &mut settings.overlay_show_fps,
            accent,
            tr(lang, "set_ov_fps"),
            TEXT,
        );
        ov_changed |= toggle_switch(
            ui,
            &mut settings.overlay_show_ping,
            accent,
            tr(lang, "set_ov_ping"),
            TEXT,
        );
        ov_changed |= toggle_switch(
            ui,
            &mut settings.overlay_show_gpu,
            accent,
            tr(lang, "set_ov_gpu"),
            TEXT,
        );
        ov_changed |= toggle_switch(
            ui,
            &mut settings.overlay_show_cpu_ram,
            accent,
            tr(lang, "set_ov_cpu_ram"),
            TEXT,
        );
        ov_changed |= toggle_switch(
            ui,
            &mut settings.overlay_show_net,
            accent,
            tr(lang, "set_ov_net"),
            TEXT,
        );
        if ov_changed {
            settings.save();
            overlay.set_options(settings.overlay_options());
        }

        if toggle_switch(
            ui,
            &mut settings.overlay_auto_in_game,
            accent,
            tr(lang, "set_ov_auto_game"),
            TEXT,
        ) {
            settings.save();
            telemetry.set_overlay_auto_in_game(settings.overlay_auto_in_game);
        }
    });
}

fn draw_behavior_card(
    ui: &mut Ui,
    state: &mut PagesState,
    settings: &mut AppSettings,
    telemetry: &TelemetryService,
    tray: &TrayController,
    uictx: &mut UiCtx<'_>,
) {
    let lang = uictx.lang;
    let accent = uictx.accent;
    section_header(ui, tr(lang, "settings_behavior_sec"), uictx.anim, 2);

    card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 9.0;

        if toggle_switch(
            ui,
            &mut settings.minimize_to_tray,
            accent,
            tr(lang, "set_min_to_tray"),
            TEXT,
        ) {
            settings.save();
        }

        if toggle_switch(
            ui,
            &mut settings.auto_game_mode,
            accent,
            tr(lang, "auto_gm_label"),
            TEXT,
        ) {
            settings.save();
            telemetry.set_auto_game_mode(settings.auto_game_mode);
        }

        if toggle_switch(
            ui,
            &mut state.autostart_enabled,
            accent,
            tr(lang, "autostart_label"),
            TEXT,
        ) && !win_sys::set_aether_autostart(state.autostart_enabled, settings.start_in_tray)
        {
            state.autostart_enabled = win_sys::is_aether_autostart_enabled();
        }

        if state.autostart_enabled {
            ui.horizontal(|ui| {
                ui.add_space(18.0);
                if toggle_switch(
                    ui,
                    &mut settings.start_in_tray,
                    accent,
                    tr(lang, "autostart_tray_label"),
                    SUBTEXT,
                ) {
                    settings.save();
                    let _ = win_sys::set_aether_autostart(true, settings.start_in_tray);
                }
            });
        }

        if toggle_switch(
            ui,
            &mut settings.hotkeys_enabled,
            accent,
            tr(lang, "hotkeys_label"),
            TEXT,
        ) {
            settings.save();
            tray.set_hotkeys_enabled(settings.hotkeys_enabled);
        }
    });
}

fn draw_telemetry_card(
    ui: &mut Ui,
    state: &mut PagesState,
    settings: &mut AppSettings,
    telemetry: &TelemetryService,
    uictx: &mut UiCtx<'_>,
    actions: &mut SettingsActions,
) {
    let lang = uictx.lang;
    let accent = uictx.accent;
    let reset_done = state
        .settings_reset_until
        .map(|u| Instant::now() < u)
        .unwrap_or(false);
    if reset_done {
        ui.ctx().request_repaint_after(Duration::from_millis(200));
    }

    section_header(ui, tr(lang, "settings_telemetry_sec"), uictx.anim, 3);
    card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 10.0;

        ui.horizontal_wrapped(|ui| {
            ui.label(
                RichText::new(tr(lang, "set_poll_label"))
                    .font(font_reg(12.0))
                    .color(SUBTEXT),
            );
            ui.add_space(6.0);
            for (ms, key) in [
                (500u64, "set_poll_fast"),
                (1000u64, "set_poll_norm"),
                (2000u64, "set_poll_eco"),
            ] {
                if chip_button(ui, tr(lang, key), settings.poll_interval_ms == ms, accent).clicked()
                {
                    settings.poll_interval_ms = ms;
                    settings.save();
                    telemetry.set_poll_interval_ms(ms);
                }
            }
        });

        if toggle_switch(
            ui,
            &mut settings.enable_ping_monitor,
            accent,
            tr(lang, "set_ping_enable"),
            TEXT,
        ) {
            settings.save();
            telemetry.set_ping_enabled(settings.enable_ping_monitor);
        }

        ui.add_space(4.0);
        let reset_lbl = if reset_done {
            format!("✓ {}", tr(lang, "btn_settings_reset_done"))
        } else {
            tr(lang, "btn_reset_settings").to_string()
        };
        if styled_button(
            ui,
            &reset_lbl,
            ButtonStyle::secondary(34.0)
                .width(250.0)
                .hover(CRIT)
                .text(SUBTEXT),
        )
        .clicked()
        {
            actions.reset = true;
            state.settings_reset_until = Some(Instant::now() + Duration::from_secs(2));
        }
    });
}
