use super::{load_badge, ping_badge, temp_badge, PagesState, UiCtx};
use crate::config::{
    fmt_freq_ghz, fmt_threads_count, level_color, temp_color, tr, AppSettings, HomeViewMode, Lang,
    CRIT, DIM, GREEN, OK, SUBTEXT, TEXT, WARN,
};
use crate::sensors::{best_cpu_temp, fmt_up_sec_lang, hb_lang, hr_lang, TelemetrySnapshot};
use crate::widgets::{
    card_frame, chip_button, draw_graph, draw_panel, draw_pill, draw_radial_gauge, draw_table,
    font_bold, font_reg, hero_banner_frame, section_header, GraphPanel, RadialGauge, TableRow,
};
use crate::win_sys;
use egui::{Align, Layout, RichText, Sense, Ui, Vec2};
use std::time::{Duration, Instant};

pub fn draw_overview(
    ui: &mut Ui,
    snap: &TelemetrySnapshot,
    state: &mut PagesState,
    settings: &AppSettings,
    uictx: &mut UiCtx<'_>,
) {
    if settings.show_mood_banner {
        draw_mood_banner(ui, snap, state, uictx);
        ui.add_space(10.0);
    }

    section_header(ui, tr(uictx.lang, "sys_overview"), uictx.anim, 0);

    match settings.home_view_mode {
        HomeViewMode::New => draw_new_gauges(ui, snap, uictx),
        HomeViewMode::Standard => draw_standard_graphs(ui, snap, uictx),
    }

    ui.add_space(8.0);
    draw_system_snapshot(ui, snap, uictx);
}

fn draw_mood_banner(
    ui: &mut Ui,
    snap: &TelemetrySnapshot,
    state: &mut PagesState,
    uictx: &mut UiCtx<'_>,
) {
    let lang = uictx.lang;
    let cpu_pct = snap.cpu.unwrap_or(0.0);
    let mem_pct = snap.mem_pct.unwrap_or(0.0);
    let gpu_temp = snap.gpu_temps.values().next().copied().unwrap_or(0.0);
    let cpu_temp = best_cpu_temp(&snap.temps).unwrap_or(0.0);
    let gpu_load = snap.gpu_load.unwrap_or(0.0);

    let (mood_title, mood_sub, mood_col) = if snap.active_game.is_some() {
        (
            tr(lang, "mood_game_title"),
            tr(lang, "mood_game_sub"),
            GREEN,
        )
    } else if cpu_pct >= 80.0 || mem_pct >= 88.0 || gpu_temp >= 82.0 || cpu_temp >= 85.0 {
        (tr(lang, "mood_warm_title"), tr(lang, "mood_warm_sub"), WARN)
    } else if cpu_pct >= 30.0 || gpu_load >= 35.0 {
        (
            tr(lang, "mood_working_title"),
            tr(lang, "mood_working_sub"),
            OK,
        )
    } else {
        (
            tr(lang, "mood_calm_title"),
            tr(lang, "mood_calm_sub"),
            GREEN,
        )
    };

    hero_banner_frame(mood_col).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
            ui.painter().circle_filled(dot_rect.center(), 4.2, mood_col);

            ui.add_space(6.0);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                ui.horizontal(|ui| {
                    ui.label(RichText::new(mood_title).font(font_bold(14.5)).color(TEXT));
                    if let Some(ref game) = snap.active_game {
                        ui.add_space(6.0);
                        draw_pill(ui, game, GREEN);
                    }
                });
                ui.label(RichText::new(mood_sub).font(font_reg(11.5)).color(SUBTEXT));
            });

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let trim_cooling = state
                    .trim_cooldown_until
                    .map(|u| Instant::now() < u)
                    .unwrap_or(false);
                if mem_pct >= 82.0 && !trim_cooling {
                    if chip_button(ui, tr(lang, "quick_trim_now"), true, uictx.accent).clicked() {
                        state.trim_freed_bytes = win_sys::empty_all_working_sets();
                        state.trim_cooldown_until = Some(Instant::now() + Duration::from_secs(5));
                    }
                } else {
                    if let Some(ms) = snap.ping_ms {
                        let (_, p_col) = ping_badge(ms, lang);
                        draw_pill(ui, &format!("{:.0} {}", ms, tr(lang, "unit_ms")), p_col);
                    }
                    if gpu_temp > 0.0 {
                        draw_pill(ui, &format!("GPU {:.0}°C", gpu_temp), temp_color(gpu_temp));
                    }
                }
            });
        });
    });
}

fn net_and_disk_labels(snap: &TelemetrySnapshot, lang: Lang) -> (String, String, String, String) {
    let net_val = format!("↓ {}", hr_lang(snap.net_down_rate, lang));
    let net_sub = format!(
        "{}: ↑ {}",
        tr(lang, "up_short"),
        hr_lang(snap.net_up_rate, lang)
    );
    let dio_val = format!(
        "{} {}",
        tr(lang, "read_short"),
        hr_lang(snap.disk_read_rate, lang)
    );
    let dio_sub = format!(
        "{}: {}",
        tr(lang, "write_short"),
        hr_lang(snap.disk_write_rate, lang)
    );
    (net_val, net_sub, dio_val, dio_sub)
}

fn draw_new_gauges(ui: &mut Ui, snap: &TelemetrySnapshot, uictx: &mut UiCtx<'_>) {
    let lang = uictx.lang;
    let na = tr(lang, "na");
    let cpu_short = if lang == Lang::RU { "ЦП" } else { "CPU" };
    let ram_short = tr(lang, "ram_bar_label");

    let cpu_center = snap
        .cpu
        .map(|v| format!("{:.0}%", v))
        .unwrap_or_else(|| na.to_string());
    let cpu_sub = snap
        .freq_smooth
        .map(|f| fmt_freq_ghz(f, lang))
        .unwrap_or_else(|| fmt_threads_count(lang, snap.per_cpu.len()));

    let ram_center = snap
        .mem_pct
        .map(|v| format!("{:.0}%", v))
        .unwrap_or_else(|| na.to_string());
    let ram_sub = if snap.mem_total > 0 {
        hb_lang(snap.mem_used as f64, lang)
    } else {
        na.to_string()
    };

    let (gpu_center, gpu_sub, gpu_pct, gpu_col) = if let Some(g) = snap.gpus.first() {
        let u = g.util_pct.unwrap_or(0.0);
        let t_sub = g
            .temp_c
            .map(|t| format!("{:.0}°C", t))
            .unwrap_or_else(|| na.to_string());
        let col = g.temp_c.map(temp_color).unwrap_or(OK);
        (format!("{:.0}%", u), t_sub, u, col)
    } else {
        (na.to_string(), na.to_string(), 0.0, DIM)
    };

    let (disk_title, disk_center, disk_sub, disk_pct, disk_col) =
        if let Some(v) = snap.parts.first() {
            (
                v.mount.as_str(),
                format!("{:.0}%", v.percent),
                format!(
                    "{} {}",
                    hb_lang((v.total.saturating_sub(v.used)) as f64, lang),
                    tr(lang, "disk_free_short")
                ),
                v.percent,
                level_color(v.percent as f32),
            )
        } else {
            (
                tr(lang, "card_dio"),
                na.to_string(),
                " ".to_string(),
                0.0,
                OK,
            )
        };

    ui.columns(4, |cols| {
        draw_radial_gauge(
            &mut cols[0],
            &RadialGauge {
                id: "gauge_cpu",
                title: cpu_short,
                value: &cpu_center,
                sub: &cpu_sub,
                pct: snap.cpu.unwrap_or(0.0),
                color: uictx.accent,
                delay_ms: 0.0,
            },
            uictx.anim,
        );
        draw_radial_gauge(
            &mut cols[1],
            &RadialGauge {
                id: "gauge_ram",
                title: ram_short,
                value: &ram_center,
                sub: &ram_sub,
                pct: snap.mem_pct.unwrap_or(0.0),
                color: GREEN,
                delay_ms: 40.0,
            },
            uictx.anim,
        );
        draw_radial_gauge(
            &mut cols[2],
            &RadialGauge {
                id: "gauge_gpu",
                title: "GPU",
                value: &gpu_center,
                sub: &gpu_sub,
                pct: gpu_pct,
                color: gpu_col,
                delay_ms: 80.0,
            },
            uictx.anim,
        );
        draw_radial_gauge(
            &mut cols[3],
            &RadialGauge {
                id: "gauge_fourth",
                title: disk_title,
                value: &disk_center,
                sub: &disk_sub,
                pct: disk_pct,
                color: disk_col,
                delay_ms: 120.0,
            },
            uictx.anim,
        );
    });

    let (net_val, net_sub, dio_val, dio_sub) = net_and_disk_labels(snap, lang);
    ui.add_space(10.0);
    ui.columns(2, |cols| {
        let items = [
            (tr(lang, "card_net"), &net_val, &net_sub, OK),
            (tr(lang, "card_dio"), &dio_val, &dio_sub, WARN),
        ];
        for (col_ui, (title, val, sub, val_col)) in cols.iter_mut().zip(items) {
            card_frame().show(col_ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(title).font(font_bold(11.0)).color(DIM));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(val).font(font_bold(16.0)).color(val_col));
                    });
                });
                ui.add_space(3.0);
                ui.label(RichText::new(sub).font(font_reg(11.5)).color(SUBTEXT));
            });
        }
    });
}

fn draw_standard_graphs(ui: &mut Ui, snap: &TelemetrySnapshot, uictx: &mut UiCtx<'_>) {
    let lang = uictx.lang;
    let na = tr(lang, "na");
    let (net_val, net_sub, dio_val, dio_sub) = net_and_disk_labels(snap, lang);

    let cpu_val = snap
        .cpu
        .map(|v| format!("{:.1}%", v))
        .unwrap_or_else(|| na.to_string());
    let cpu_sub = format!(
        "{}{}",
        fmt_threads_count(lang, snap.per_cpu.len()),
        snap.freq_smooth
            .map(|f| format!("  ·  {}", fmt_freq_ghz(f, lang)))
            .unwrap_or_default()
    );

    let mem_val = snap
        .mem_pct
        .map(|v| format!("{:.1}%", v))
        .unwrap_or_else(|| na.to_string());
    let mem_sub = if snap.mem_total > 0 {
        format!(
            "{} / {}",
            hb_lang(snap.mem_used as f64, lang),
            hb_lang(snap.mem_total as f64, lang)
        )
    } else {
        " ".to_string()
    };

    let pct_fmt = |v: f64| format!("{:.1}%", v);
    let rate_fmt = |v: f64| hr_lang(Some(v), lang);

    ui.columns(2, |cols| {
        cols[0].spacing_mut().item_spacing.y = 10.0;
        cols[1].spacing_mut().item_spacing.y = 10.0;

        draw_panel(
            &mut cols[0],
            &GraphPanel {
                title: tr(lang, "card_cpu"),
                badge: snap.cpu.map(|v| load_badge(v, lang)),
                value: &cpu_val,
                sub: &cpu_sub,
                series: &[(&snap.hist_cpu, uictx.accent)],
                fixed_max: Some(100.0),
                delay_ms: 0.0,
                hover_fmt: Some(&pct_fmt),
            },
            uictx.anim,
        );
        draw_panel(
            &mut cols[1],
            &GraphPanel {
                title: tr(lang, "card_ram"),
                badge: snap.mem_pct.map(|v| load_badge(v, lang)),
                value: &mem_val,
                sub: &mem_sub,
                series: &[(&snap.hist_mem, GREEN)],
                fixed_max: Some(100.0),
                delay_ms: 55.0,
                hover_fmt: Some(&pct_fmt),
            },
            uictx.anim,
        );
        draw_panel(
            &mut cols[0],
            &GraphPanel {
                title: tr(lang, "card_net"),
                badge: None,
                value: &net_val,
                sub: &net_sub,
                series: &[(&snap.hist_down, OK), (&snap.hist_up, GREEN)],
                fixed_max: None,
                delay_ms: 110.0,
                hover_fmt: Some(&rate_fmt),
            },
            uictx.anim,
        );
        draw_panel(
            &mut cols[1],
            &GraphPanel {
                title: tr(lang, "card_dio"),
                badge: None,
                value: &dio_val,
                sub: &dio_sub,
                series: &[(&snap.hist_dr, WARN), (&snap.hist_dw, CRIT)],
                fixed_max: None,
                delay_ms: 165.0,
                hover_fmt: Some(&rate_fmt),
            },
            uictx.anim,
        );
    });

    if let Some(gpu) = snap.gpus.first() {
        ui.add_space(10.0);
        let gpu_val = gpu
            .util_pct
            .map(|u| format!("{:.0}%", u))
            .unwrap_or_else(|| na.to_string());
        let mut sub_parts = vec![gpu.name.clone()];
        if gpu.vram_total > 0 {
            sub_parts.push(format!(
                "{}: {} / {}",
                tr(lang, "vram_bar_label"),
                hb_lang(gpu.vram_used as f64, lang),
                hb_lang(gpu.vram_total as f64, lang)
            ));
        }
        if let Some(p) = gpu.power_w {
            sub_parts.push(format!("{:.1} {}", p, tr(lang, "unit_watt")));
        }
        if let Some(f) = gpu.fan_pct {
            sub_parts.push(format!("{}: {:.0}%", tr(lang, "fans_label"), f));
        }

        let gpu_badge = gpu.temp_c.map(|t| temp_badge(t, lang));
        let reveal = uictx.anim.graph_reveal(195.0);
        card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(tr(lang, "card_gpu"))
                        .font(font_bold(11.5))
                        .color(DIM),
                );
                if let Some((bt, bc)) = gpu_badge {
                    ui.add_space(6.0);
                    let lbl = gpu
                        .temp_c
                        .map(|t| format!("{} · {:.0}°C", bt, t))
                        .unwrap_or_else(|| bt.to_string());
                    draw_pill(ui, &lbl, bc);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(&gpu_val).font(font_bold(19.0)).color(TEXT));
                });
            });
            ui.add_space(8.0);
            draw_graph(
                ui,
                &[(&snap.hist_gpu, OK)],
                Some(100.0),
                66.0,
                reveal,
                Some(&pct_fmt),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new(sub_parts.join("  ·  "))
                    .font(font_reg(11.5))
                    .color(SUBTEXT),
            );
        });
    }
}

fn draw_system_snapshot(ui: &mut Ui, snap: &TelemetrySnapshot, uictx: &mut UiCtx<'_>) {
    let lang = uictx.lang;
    let na = tr(lang, "na");
    section_header(ui, tr(lang, "sys_pulse"), uictx.anim, 1);

    let mut rows = Vec::new();
    if let Some(t) = best_cpu_temp(&snap.temps) {
        rows.push(TableRow::colored(
            tr(lang, "cpu_temp"),
            format!("{:.1} °C", t),
            Some("cpu_temp_tip"),
            temp_color(t),
        ));
    }

    if let Some((g_name, &g_val)) = snap.gpu_temps.iter().next() {
        rows.push(TableRow::colored(
            tr(lang, "gpu_temp"),
            format!("{:.1} °C  ({})", g_val, g_name),
            Some("gpu_temp_tip"),
            temp_color(g_val),
        ));
    }

    let cpu_short = if lang == Lang::RU { "ЦП" } else { "CPU" };
    let peak_str = if snap.peak_gpu_temp > 0.0 {
        format!(
            "{} {:.1}%  ·  GPU {:.1} °C",
            cpu_short, snap.peak_cpu, snap.peak_gpu_temp
        )
    } else {
        format!("{} {:.1}%", cpu_short, snap.peak_cpu)
    };
    rows.push(TableRow::plain(
        tr(lang, "session_peaks"),
        peak_str,
        Some("session_peaks_tip"),
    ));

    let swap_str = match snap.swap_pct {
        Some(pct) => format!(
            "{:.1}%  ({} / {})",
            pct,
            hb_lang(snap.swap_used as f64, lang),
            hb_lang(snap.swap_total as f64, lang)
        ),
        None => na.to_string(),
    };
    rows.push(TableRow::plain(
        tr(lang, "swap_page"),
        swap_str,
        Some("swap_tip"),
    ));
    rows.push(TableRow::plain(
        tr(lang, "active_procs"),
        if snap.procs > 0 {
            snap.procs.to_string()
        } else {
            na.to_string()
        },
        Some("active_procs_tip"),
    ));
    rows.push(TableRow::plain(
        tr(lang, "sys_uptime"),
        fmt_up_sec_lang(win_sys::system_uptime_secs(), lang),
        Some("sys_uptime_tip"),
    ));

    draw_table(
        ui,
        "overview_tbl",
        &rows,
        lang,
        uictx.accent,
        uictx.anim,
        80.0,
    );
}
