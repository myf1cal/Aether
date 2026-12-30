use super::{PagesState, UiCtx};
use crate::config::{
    blend_color, temp_color, tr, AppSettings, BG, BORDER, CARD, CRIT, DIM, GREEN, LINE, OK,
    SUBTEXT, TEXT, WARN,
};
use crate::fps::FpsSnapshot;
use crate::gaming::{GameLibraryItem, GamingService, GamingSnapshot};
use crate::sensors::{fmt_up_sec_lang, hb_lang, TelemetrySnapshot};
use crate::widgets::{
    attach_dark_tooltip, card_frame, chip_button, draw_pill, font_bold, font_reg,
    hero_banner_frame, section_header, styled_button, toggle_switch, ButtonStyle,
};
use crate::win_sys::{self, GameSource, PowerPlan};
use egui::{Align, Color32, Layout, Pos2, RichText, Rounding, Sense, Stroke, Ui, Vec2};
use std::collections::HashMap;

pub fn draw_gaming(
    ui: &mut Ui,
    snap: &TelemetrySnapshot,
    fps_snap: FpsSnapshot,
    state: &mut PagesState,
    gaming: &GamingService,
    settings: &mut AppSettings,
    uictx: &mut UiCtx<'_>,
) -> Option<PowerPlan> {
    let g_snap = gaming.snapshot();

    let new_plan = draw_turbo_card(ui, &g_snap, gaming, uictx);
    ui.add_space(8.0);
    draw_live_game_card(ui, &g_snap, fps_snap, uictx);
    ui.add_space(8.0);
    draw_games_library_card(ui, snap, &g_snap, state, gaming, settings, uictx);
    new_plan
}

fn draw_turbo_card(
    ui: &mut Ui,
    g_snap: &GamingSnapshot,
    gaming: &GamingService,
    uictx: &mut UiCtx<'_>,
) -> Option<PowerPlan> {
    let lang = uictx.lang;
    let accent = uictx.accent;
    let turbo = &g_snap.turbo;
    let mut new_plan = None;
    section_header(ui, tr(lang, "gaming_turbo_sec"), uictx.anim, 0);

    let banner_tint = if turbo.active { GREEN } else { accent };
    hero_banner_frame(banner_tint).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            let (dot_r, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
            ui.painter().circle_filled(dot_r.center(), 4.2, banner_tint);

            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                ui.label(
                    RichText::new(if turbo.active {
                        tr(lang, "turbo_active_title")
                    } else {
                        tr(lang, "turbo_idle_title")
                    })
                    .font(font_bold(15.0))
                    .color(TEXT),
                );
                ui.label(
                    RichText::new(if turbo.active {
                        tr(lang, "turbo_active_sub")
                    } else {
                        tr(lang, "turbo_idle_sub")
                    })
                    .font(font_reg(11.5))
                    .color(SUBTEXT),
                );
            });
        });

        if turbo.active {
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                draw_pill(
                    ui,
                    &format!(
                        "{}: {}",
                        tr(lang, "btn_trim_done"),
                        hb_lang(turbo.freed_ram_bytes as f64, lang)
                    ),
                    GREEN,
                );
                if turbo.dns_flushed {
                    draw_pill(ui, tr(lang, "turbo_dns_ok"), OK);
                }
                draw_pill(ui, tr(lang, "turbo_plan_high"), WARN);
            });
        }

        ui.add_space(12.0);
        if turbo.active {
            if styled_button(
                ui,
                tr(lang, "btn_turbo_off"),
                ButtonStyle::secondary(38.0).hover(CRIT),
            )
            .clicked()
            {
                new_plan = Some(gaming.deactivate_turbo());
            }
        } else if styled_button(
            ui,
            tr(lang, "btn_turbo_on"),
            ButtonStyle::primary(accent, 38.0),
        )
        .clicked()
        {
            new_plan = Some(gaming.activate_turbo());
        }
    });
    new_plan
}

fn draw_live_game_card(
    ui: &mut Ui,
    g_snap: &GamingSnapshot,
    fps_snap: FpsSnapshot,
    uictx: &mut UiCtx<'_>,
) {
    let lang = uictx.lang;
    let accent = uictx.accent;
    section_header(ui, tr(lang, "gaming_live_sec"), uictx.anim, 1);

    let Some(ref live) = g_snap.live_session else {
        card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new(tr(lang, "gaming_no_active"))
                    .font(font_reg(12.0))
                    .color(SUBTEXT),
            );
        });
        return;
    };

    let na = tr(lang, "na");
    let gpu_t_s = if live.peak_gpu_temp > 0.0 {
        format!("{:.1} °C", live.peak_gpu_temp)
    } else {
        na.to_string()
    };
    let cpu_t_s = if live.peak_cpu_temp > 0.0 {
        format!("{:.1} °C", live.peak_cpu_temp)
    } else {
        na.to_string()
    };

    card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(RichText::new(&live.game).font(font_bold(15.0)).color(TEXT));
            ui.add_space(6.0);
            draw_pill(ui, &fmt_up_sec_lang(live.duration_secs(), lang), GREEN);
            if let Some(fps) = fps_snap.fps {
                let fc = if fps >= 60.0 {
                    GREEN
                } else if fps >= 30.0 {
                    WARN
                } else {
                    CRIT
                };
                draw_pill(ui, &format!("{:.0} FPS", fps.round()), fc);
            }
            if live.turbo_used {
                draw_pill(ui, tr(lang, "gaming_turbo_badge"), accent);
            }
        });
        ui.add_space(10.0);

        egui::Grid::new("live_game_grid")
            .num_columns(2)
            .spacing([20.0, 8.0])
            .min_col_width(160.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new(tr(lang, "gaming_avg_cpu"))
                        .font(font_reg(12.0))
                        .color(DIM),
                );
                ui.label(
                    RichText::new(format!("{:.1}%  /  {:.1}%", live.avg_cpu(), live.peak_cpu))
                        .font(font_bold(12.5))
                        .color(TEXT),
                );
                ui.end_row();

                ui.label(
                    RichText::new(tr(lang, "gaming_avg_gpu"))
                        .font(font_reg(12.0))
                        .color(DIM),
                );
                ui.label(
                    RichText::new(format!("{:.1}%  /  {:.1}%", live.avg_gpu(), live.peak_gpu))
                        .font(font_bold(12.5))
                        .color(OK),
                );
                ui.end_row();

                ui.label(
                    RichText::new(tr(lang, "gaming_peak_temps"))
                        .font(font_reg(12.0))
                        .color(DIM),
                );
                let t_col = if live.peak_gpu_temp > 0.0 {
                    temp_color(live.peak_gpu_temp)
                } else {
                    TEXT
                };
                ui.label(
                    RichText::new(format!("{}  /  {}", gpu_t_s, cpu_t_s))
                        .font(font_bold(12.5))
                        .color(t_col),
                );
                ui.end_row();

                if live.peak_vram_bytes > 0 {
                    ui.label(
                        RichText::new(tr(lang, "gaming_peak_vram"))
                            .font(font_reg(12.0))
                            .color(DIM),
                    );
                    ui.label(
                        RichText::new(hb_lang(live.peak_vram_bytes as f64, lang))
                            .font(font_bold(12.5))
                            .color(TEXT),
                    );
                    ui.end_row();
                }
            });
    });
}

fn draw_games_library_card(
    ui: &mut Ui,
    snap: &TelemetrySnapshot,
    g_snap: &GamingSnapshot,
    state: &mut PagesState,
    gaming: &GamingService,
    settings: &mut AppSettings,
    uictx: &mut UiCtx<'_>,
) {
    let lang = uictx.lang;
    let accent = uictx.accent;
    let library = g_snap.library_items();

    ui.horizontal(|ui| {
        section_header(ui, tr(lang, "gaming_library_sec"), uictx.anim, 2);
        if !library.is_empty() {
            ui.add_space(6.0);
            draw_pill(ui, &library.len().to_string(), accent);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let scan_lbl = if g_snap.scanning {
                tr(lang, "gaming_scanning")
            } else {
                tr(lang, "gaming_scan_btn")
            };
            if chip_button(ui, scan_lbl, false, accent).clicked() && !g_snap.scanning {
                state.game_icons.clear();
                gaming.rescan_games(Some(ui.ctx().clone()));
            }
        });
    });

    card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(
            RichText::new(tr(lang, "gaming_library_sub"))
                .font(font_reg(11.5))
                .color(SUBTEXT),
        );
        ui.add_space(8.0);

        ui.horizontal(|ui| {
            let add_w = 110.0;
            let input_w = (ui.available_width() - add_w - 8.0).max(160.0);
            let resp = ui.add_sized(
                [input_w, 32.0],
                egui::TextEdit::singleline(&mut state.custom_game_input)
                    .hint_text(tr(lang, "gaming_custom_hint"))
                    .font(font_reg(12.0))
                    .margin(egui::Margin::symmetric(10.0, 6.0)),
            );
            let submit = (resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)))
                || styled_button(
                    ui,
                    tr(lang, "gaming_btn_add"),
                    ButtonStyle::primary(accent, 32.0)
                        .width(add_w)
                        .enabled(!state.custom_game_input.trim().is_empty()),
                )
                .clicked();

            if submit {
                if let Some((updated, paths)) =
                    gaming.add_custom_game(&state.custom_game_input, None)
                {
                    settings.custom_games = updated;
                    settings.custom_game_paths = paths;
                    settings.disabled_games = gaming.snapshot().disabled_games;
                    settings.save();
                }
                state.custom_game_input.clear();
            }
        });

        draw_fullscreen_quick_add(ui, snap, &library, gaming, settings, lang, accent);

        ui.add_space(10.0);
        let (sep_r, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 1.0), Sense::hover());
        ui.painter().rect_filled(sep_r, Rounding::ZERO, BORDER);
        ui.add_space(10.0);

        if library.len() > 6 {
            ui.add_sized(
                [ui.available_width(), 30.0],
                egui::TextEdit::singleline(&mut state.game_search)
                    .hint_text(tr(lang, "gaming_search_hint"))
                    .font(font_reg(12.0))
                    .margin(egui::Margin::symmetric(10.0, 5.0)),
            );
            ui.add_space(8.0);
        }

        let needle = state.game_search.trim().to_lowercase();
        let filtered: Vec<_> = library
            .iter()
            .filter(|g| {
                needle.is_empty()
                    || g.title.to_lowercase().contains(&needle)
                    || g.exe_name.contains(&needle)
            })
            .collect();

        if g_snap.scanning && library.is_empty() {
            ui.label(
                RichText::new(tr(lang, "gaming_scanning"))
                    .font(font_reg(12.0))
                    .color(SUBTEXT),
            );
            return;
        }
        if filtered.is_empty() {
            ui.label(
                RichText::new(tr(lang, "gaming_empty_lib"))
                    .font(font_reg(12.0))
                    .color(SUBTEXT),
            );
            return;
        }

        let ctx = ui.ctx().clone();
        let mut action = None;

        for (idx, item) in filtered.iter().enumerate() {
            if let Some(act) = draw_game_row(ui, &ctx, item, &mut state.game_icons, lang, accent) {
                action = Some(act);
            }
            if idx + 1 < filtered.len() {
                ui.add_space(6.0);
            }
        }

        match action {
            Some(GameRowAction::Toggle(exe, en)) => {
                settings.disabled_games = gaming.set_game_enabled(&exe, en);
                settings.save();
            }
            Some(GameRowAction::Remove(exe)) => {
                let (updated, paths) = gaming.remove_custom_game(&exe);
                settings.custom_games = updated;
                settings.custom_game_paths = paths;
                settings.disabled_games = gaming.snapshot().disabled_games;
                settings.save();
            }
            None => {}
        }
    });
}

fn draw_fullscreen_quick_add(
    ui: &mut Ui,
    snap: &TelemetrySnapshot,
    library: &[GameLibraryItem],
    gaming: &GamingService,
    settings: &mut AppSettings,
    lang: crate::config::Lang,
    accent: Color32,
) {
    let mut quick_candidates: Vec<(String, String)> = Vec::new();
    for p in &snap.top_processes {
        if !snap.fullscreen_pids.contains(&p.pid) {
            continue;
        }
        let low = p.name.to_lowercase();
        if !low.ends_with(".exe")
            || win_sys::is_excluded_non_game_exe(&low)
            || library.iter().any(|g| g.exe_name == low)
            || quick_candidates.iter().any(|(n, _)| n == &low)
        {
            continue;
        }
        quick_candidates.push((low, p.exe_path.clone()));
        if quick_candidates.len() >= 6 {
            break;
        }
    }
    if quick_candidates.is_empty() {
        return;
    }

    ui.add_space(10.0);
    ui.label(
        RichText::new(tr(lang, "gaming_quick_add"))
            .font(font_reg(11.0))
            .color(DIM),
    );
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        for (cand, cand_path) in quick_candidates {
            if chip_button(ui, &format!("+ {}", cand), false, accent).clicked() {
                if let Some((updated, paths)) = gaming.add_custom_game(&cand, Some(&cand_path)) {
                    settings.custom_games = updated;
                    settings.custom_game_paths = paths;
                    settings.disabled_games = gaming.snapshot().disabled_games;
                    settings.save();
                }
            }
        }
    });
}

enum GameRowAction {
    Toggle(String, bool),
    Remove(String),
}

fn draw_game_row(
    ui: &mut Ui,
    ctx: &egui::Context,
    item: &GameLibraryItem,
    icon_cache: &mut HashMap<String, Option<egui::TextureHandle>>,
    lang: crate::config::Lang,
    accent: Color32,
) -> Option<GameRowAction> {
    let mut action = None;
    let row_bg = if item.enabled {
        CARD
    } else {
        blend_color(CARD, BG, 0.35)
    };
    egui::Frame::none()
        .fill(row_bg)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .rounding(Rounding::same(10.0))
        .inner_margin(egui::Margin::symmetric(10.0, 8.0))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                let (icon_rect, icon_resp) =
                    ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                if let Some(tex) = get_or_load_game_icon(ctx, icon_cache, &item.exe_path) {
                    let tint = if item.enabled {
                        Color32::WHITE
                    } else {
                        Color32::from_rgba_unmultiplied(180, 180, 180, 150)
                    };
                    ui.painter().image(
                        tex.id(),
                        icon_rect,
                        egui::Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(1.0, 1.0)),
                        tint,
                    );
                } else {
                    draw_fallback_game_icon(
                        ui.painter(),
                        icon_rect,
                        if item.enabled { accent } else { DIM },
                    );
                }
                if !item.exe_path.is_empty() {
                    attach_dark_tooltip(icon_resp, &item.exe_path);
                }

                ui.add_space(8.0);

                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.horizontal(|ui| {
                        let title_col = if item.enabled { TEXT } else { DIM };
                        let t_resp = ui.label(
                            RichText::new(&item.title)
                                .font(font_bold(12.5))
                                .color(title_col),
                        );
                        if !item.exe_path.is_empty() {
                            attach_dark_tooltip(t_resp, &item.exe_path);
                        }
                        let (src_key, src_col) = match item.source {
                            GameSource::Recent => ("gaming_src_recent", OK),
                            GameSource::Steam => ("gaming_src_steam", accent),
                            GameSource::Epic => ("gaming_src_epic", WARN),
                            GameSource::Custom => ("gaming_src_custom", GREEN),
                        };
                        draw_pill(ui, tr(lang, src_key), src_col);
                    });
                    ui.label(
                        RichText::new(&item.exe_name)
                            .font(font_reg(10.5))
                            .color(DIM),
                    );
                });

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if item.removable {
                        if styled_button(
                            ui,
                            "×",
                            ButtonStyle::secondary(24.0)
                                .width(26.0)
                                .hover(CRIT)
                                .text(SUBTEXT),
                        )
                        .clicked()
                        {
                            action = Some(GameRowAction::Remove(item.exe_name.clone()));
                        }
                        ui.add_space(4.0);
                    }

                    let mut en = item.enabled;
                    let status_lbl = if en {
                        tr(lang, "gaming_gm_on")
                    } else {
                        tr(lang, "gaming_gm_off")
                    };
                    let status_col = if en { GREEN } else { DIM };
                    if toggle_switch(ui, &mut en, GREEN, "", DIM) {
                        action = Some(GameRowAction::Toggle(item.exe_name.clone(), en));
                    }
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(status_lbl)
                            .font(font_reg(11.0))
                            .color(status_col),
                    );
                });
            });
        });
    action
}

fn get_or_load_game_icon(
    ctx: &egui::Context,
    cache: &mut HashMap<String, Option<egui::TextureHandle>>,
    exe_path: &str,
) -> Option<egui::TextureHandle> {
    if exe_path.is_empty() {
        return None;
    }
    if let Some(cached) = cache.get(exe_path) {
        return cached.clone();
    }
    let tex = win_sys::extract_exe_icon_rgba(exe_path).map(|(w, h, rgba)| {
        let img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
        ctx.load_texture(
            format!("game_icon_{}", exe_path),
            img,
            egui::TextureOptions::LINEAR,
        )
    });
    cache.insert(exe_path.to_string(), tex.clone());
    tex
}

fn draw_fallback_game_icon(painter: &egui::Painter, rect: egui::Rect, col: Color32) {
    painter.rect(
        rect,
        Rounding::same(6.0),
        LINE,
        Stroke::new(1.0_f32, BORDER),
    );
    let c = rect.center();
    let s = Stroke::new(1.5_f32, col);
    let body = egui::Rect::from_center_size(c, Vec2::new(14.0, 9.0));
    painter.rect_stroke(body, Rounding::same(3.5), s);
    painter.line_segment([Pos2::new(c.x - 4.0, c.y), Pos2::new(c.x - 1.5, c.y)], s);
    painter.line_segment(
        [
            Pos2::new(c.x - 2.75, c.y - 1.25),
            Pos2::new(c.x - 2.75, c.y + 1.25),
        ],
        s,
    );
    painter.circle_filled(Pos2::new(c.x + 3.2, c.y - 1.0), 1.0, col);
    painter.circle_filled(Pos2::new(c.x + 4.8, c.y + 1.0), 1.0, col);
}
