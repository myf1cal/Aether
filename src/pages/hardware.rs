use super::{load_badge, ping_badge, temp_badge, PagesState, UiCtx};
use crate::config::{
    blend_color, fmt_freq_ghz, fmt_freq_mhz, fmt_thread_label, fmt_threads_count, temp_color, tr,
    CRIT, DIM, GREEN, LINE, OK, SUBTEXT, TEXT, WARN,
};
use crate::sensors::{
    best_cpu_temp, fmt_f64_commas_2, fmt_u64_commas, hb_lang, hr_lang, HardwareSpecs,
    TelemetrySnapshot,
};
use crate::storage::{run_drive_space_scan, SpaceScanProgress};
use crate::widgets::{
    attach_dark_tooltip, card_frame, chip_button, draw_bar_row, draw_core_heatmap, draw_panel,
    draw_pill, draw_table, font_bold, font_reg, section_header, styled_button, BarRow, ButtonStyle,
    GraphPanel, TableRow,
};
use crate::win_sys::{self, DiskHealth};
use egui::{Align, Color32, Layout, Pos2, RichText, Rounding, Sense, Ui, Vec2};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

pub fn draw_cpu(
    ui: &mut Ui,
    snap: &TelemetrySnapshot,
    specs: &HardwareSpecs,
    show_heatmap: bool,
    uictx: &mut UiCtx<'_>,
) {
    let lang = uictx.lang;
    let accent = uictx.accent;
    let na = tr(lang, "na");
    section_header(ui, tr(lang, "proc_perf"), uictx.anim, 0);

    let cpu_val = snap
        .cpu
        .map(|v| format!("{:.1}%", v))
        .unwrap_or_else(|| na.to_string());
    let freq_sub = snap
        .freq_smooth
        .map(|f| {
            format!(
                "{}  ·  {}",
                fmt_threads_count(lang, snap.per_cpu.len()),
                fmt_freq_ghz(f, lang)
            )
        })
        .unwrap_or_else(|| fmt_threads_count(lang, snap.per_cpu.len()));
    let pct_fmt = |v: f64| format!("{:.1}%", v);

    draw_panel(
        ui,
        &GraphPanel {
            title: tr(lang, "total_cpu"),
            badge: snap.cpu.map(|v| load_badge(v, lang)),
            value: &cpu_val,
            sub: &freq_sub,
            series: &[(&snap.hist_cpu, accent)],
            fixed_max: Some(100.0),
            delay_ms: 0.0,
            hover_fmt: Some(&pct_fmt),
        },
        uictx.anim,
    );

    ui.add_space(10.0);

    let freq_str = match snap.freq_smooth {
        Some(f) => match snap.freq_max {
            Some(max_f) => format!(
                "{}  ({}: {})",
                fmt_freq_mhz(f, lang),
                tr(lang, "max_short"),
                fmt_freq_mhz(max_f, lang)
            ),
            None => fmt_freq_mhz(f, lang),
        },
        None => na.to_string(),
    };

    let cpu_name_disp = if specs.cpu_model.is_empty() {
        tr(lang, "unknown").to_string()
    } else {
        specs.cpu_model.clone()
    };

    let mut rows = vec![
        TableRow::plain(tr(lang, "cpu_model"), cpu_name_disp, None),
        TableRow::plain(
            tr(lang, "phys_cores"),
            format!(
                "{}  ({})",
                specs.phys_cores,
                fmt_threads_count(lang, specs.logical_threads)
            ),
            None,
        ),
        TableRow::plain(tr(lang, "curr_freq"), freq_str, Some("curr_freq_tip")),
    ];

    let ps = tr(lang, "per_sec");
    if let (Some(ctx), Some(irq)) = (snap.ctx_per_sec, snap.irq_per_sec) {
        rows.push(TableRow::plain(
            tr(lang, "ctx_switches"),
            format!("{} {}", fmt_f64_commas_2(ctx), ps),
            Some("ctx_switches_tip"),
        ));
        rows.push(TableRow::plain(
            tr(lang, "interrupts"),
            format!("{} {}", fmt_f64_commas_2(irq), ps),
            Some("interrupts_tip"),
        ));
    }

    draw_table(ui, "cpu_tbl", &rows, lang, accent, uictx.anim, 80.0);

    if show_heatmap {
        ui.add_space(8.0);
        section_header(ui, tr(lang, "core_heatmap"), uictx.anim, 1);

        card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            draw_core_heatmap(ui, &snap.per_cpu, lang, accent);
        });
    }

    ui.add_space(8.0);
    section_header(ui, tr(lang, "core_threads"), uictx.anim, 2);

    card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        let n = snap.per_cpu.len();
        if n == 0 {
            return;
        }
        let draw_thread =
            |ui: &mut Ui, i: usize, v: f64, anim: &mut crate::widgets::UiAnimState| {
                let lbl = fmt_thread_label(lang, i);
                let id = format!("cpu_t_{}", i);
                draw_bar_row(
                    ui,
                    &BarRow {
                        id: &id,
                        label: &lbl,
                        label_w: 72.0,
                        pct: v,
                        sub: None,
                        delay_ms: 50.0 + i as f32 * 20.0,
                    },
                    anim,
                );
            };

        if n > 8 {
            let half = n.div_ceil(2);
            ui.columns(2, |cols| {
                for (i, &v) in snap.per_cpu.iter().enumerate().take(half) {
                    draw_thread(&mut cols[0], i, v, uictx.anim);
                }
                for (i, &v) in snap.per_cpu.iter().enumerate().skip(half) {
                    draw_thread(&mut cols[1], i, v, uictx.anim);
                }
            });
        } else {
            for (i, &v) in snap.per_cpu.iter().enumerate() {
                draw_thread(ui, i, v, uictx.anim);
            }
        }
    });
}

pub fn draw_memory(ui: &mut Ui, snap: &TelemetrySnapshot, uictx: &mut UiCtx<'_>) {
    let lang = uictx.lang;
    let na = tr(lang, "na");
    section_header(ui, tr(lang, "mem_mgmt"), uictx.anim, 0);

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

    draw_panel(
        ui,
        &GraphPanel {
            title: tr(lang, "ram_consumption"),
            badge: snap.mem_pct.map(|v| load_badge(v, lang)),
            value: &mem_val,
            sub: &mem_sub,
            series: &[(&snap.hist_mem, GREEN)],
            fixed_max: Some(100.0),
            delay_ms: 0.0,
            hover_fmt: Some(&pct_fmt),
        },
        uictx.anim,
    );

    ui.add_space(10.0);

    card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        let ram_sub = format!(
            "{} / {}",
            hb_lang(snap.mem_used as f64, lang),
            hb_lang(snap.mem_total as f64, lang)
        );
        draw_bar_row(
            ui,
            &BarRow {
                id: "mem_ram_bar",
                label: tr(lang, "ram_bar_label"),
                label_w: 76.0,
                pct: snap.mem_pct.unwrap_or(0.0),
                sub: Some(&ram_sub),
                delay_ms: 50.0,
            },
            uictx.anim,
        );
        ui.add_space(8.0);
        let sw_sub = format!(
            "{} / {}",
            hb_lang(snap.swap_used as f64, lang),
            hb_lang(snap.swap_total as f64, lang)
        );
        draw_bar_row(
            ui,
            &BarRow {
                id: "mem_swap_bar",
                label: tr(lang, "swap_bar_label"),
                label_w: 76.0,
                pct: snap.swap_pct.unwrap_or(0.0),
                sub: Some(&sw_sub),
                delay_ms: 75.0,
            },
            uictx.anim,
        );
    });

    ui.add_space(10.0);

    let rows = vec![
        TableRow::plain(
            tr(lang, "total_phys"),
            hb_lang(snap.mem_total as f64, lang),
            Some("total_phys_tip"),
        ),
        TableRow::plain(
            tr(lang, "used_mem"),
            hb_lang(snap.mem_used as f64, lang),
            Some("used_mem_tip"),
        ),
        TableRow::colored(
            tr(lang, "avail_ram"),
            hb_lang(snap.mem_avail as f64, lang),
            Some("avail_ram_tip"),
            GREEN,
        ),
        TableRow::plain(
            tr(lang, "swap_tot"),
            hb_lang(snap.swap_total as f64, lang),
            Some("swap_tot_tip"),
        ),
        TableRow::plain(
            tr(lang, "swap_used"),
            hb_lang(snap.swap_used as f64, lang),
            Some("swap_used_tip"),
        ),
    ];
    draw_table(ui, "mem_tbl", &rows, lang, uictx.accent, uictx.anim, 80.0);
}

fn find_drive_temp_in_sensors(
    disk_name: &str,
    temps: &std::collections::BTreeMap<String, f64>,
) -> Option<f64> {
    let low_disk = disk_name.to_lowercase();
    let token = low_disk.split([' ', '-', '_']).find(|t| t.len() >= 4);
    for (k, &v) in temps {
        let lk = k.to_lowercase();
        if let Some(tok) = token {
            if lk.contains(tok) {
                return Some(v);
            }
        }
    }
    for (k, &v) in temps {
        let lk = k.to_lowercase();
        if lk.contains("nvme") || lk.contains("ssd") || lk.contains("drive") || lk.contains("hdd") {
            return Some(v);
        }
    }
    None
}

pub fn draw_disks(
    ui: &mut Ui,
    snap: &TelemetrySnapshot,
    specs: &HardwareSpecs,
    state: &mut PagesState,
    uictx: &mut UiCtx<'_>,
) {
    let lang = uictx.lang;
    section_header(ui, tr(lang, "disk_act"), uictx.anim, 0);

    let rate_fmt = |v: f64| hr_lang(Some(v), lang);
    let read_val = format!(
        "{} {}",
        tr(lang, "read_short"),
        hr_lang(snap.disk_read_rate, lang)
    );
    let write_sub = format!(
        "{}: {}",
        tr(lang, "write_short"),
        hr_lang(snap.disk_write_rate, lang)
    );

    draw_panel(
        ui,
        &GraphPanel {
            title: tr(lang, "read_write"),
            badge: None,
            value: &read_val,
            sub: &write_sub,
            series: &[(&snap.hist_dr, WARN), (&snap.hist_dw, CRIT)],
            fixed_max: None,
            delay_ms: 0.0,
            hover_fmt: Some(&rate_fmt),
        },
        uictx.anim,
    );

    if let Some(ref io) = snap.disk_io {
        ui.add_space(10.0);
        let rows = vec![
            TableRow::plain(
                tr(lang, "tot_read"),
                hb_lang(io.read_bytes as f64, lang),
                Some("tot_read_tip"),
            ),
            TableRow::plain(
                tr(lang, "tot_write"),
                hb_lang(io.write_bytes as f64, lang),
                Some("tot_write_tip"),
            ),
            TableRow::plain(
                tr(lang, "read_ops"),
                fmt_u64_commas(io.read_count),
                Some("read_ops_tip"),
            ),
            TableRow::plain(
                tr(lang, "write_ops"),
                fmt_u64_commas(io.write_count),
                Some("write_ops_tip"),
            ),
        ];
        draw_table(
            ui,
            "disk_io_tbl",
            &rows,
            lang,
            uictx.accent,
            uictx.anim,
            80.0,
        );
    }

    if !specs.physical_disks.is_empty() {
        ui.add_space(8.0);
        draw_drive_health(ui, snap, specs, uictx);
    }

    ui.add_space(8.0);
    section_header(ui, tr(lang, "mounted_vols"), uictx.anim, 2);

    card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        for (idx, vol) in snap.parts.iter().enumerate() {
            if idx > 0 {
                ui.add_space(8.0);
            }
            let sub = format!(
                "{}  ·  {} / {}",
                vol.fs,
                hb_lang(vol.used as f64, lang),
                hb_lang(vol.total as f64, lang)
            );
            let id = format!("vol_{}", vol.mount);
            draw_bar_row(
                ui,
                &BarRow {
                    id: &id,
                    label: &vol.mount,
                    label_w: 64.0,
                    pct: vol.percent,
                    sub: Some(&sub),
                    delay_ms: 55.0 + idx as f32 * 25.0,
                },
                uictx.anim,
            );
        }
    });

    ui.add_space(8.0);
    draw_space_analyzer(ui, snap, state, uictx);
}

fn draw_drive_health(
    ui: &mut Ui,
    snap: &TelemetrySnapshot,
    specs: &HardwareSpecs,
    uictx: &mut UiCtx<'_>,
) {
    let lang = uictx.lang;
    section_header(ui, tr(lang, "disk_health_sec"), uictx.anim, 1);

    card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        for (idx, d) in specs.physical_disks.iter().enumerate() {
            if idx > 0 {
                ui.add_space(8.0);
            }
            let (h_key, h_col) = match d.health {
                DiskHealth::Healthy => ("disk_health_ok", GREEN),
                DiskHealth::Warning => ("disk_health_warn", WARN),
                DiskHealth::Unhealthy => ("disk_health_bad", CRIT),
                DiskHealth::Unknown => ("disk_health_unk", DIM),
            };
            let live_temp = d
                .temp_c
                .or_else(|| find_drive_temp_in_sensors(&d.name, &snap.temps));

            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&d.name).font(font_bold(12.5)).color(TEXT));
                if d.size_bytes > 0 {
                    ui.label(
                        RichText::new(format!("·  {}", hb_lang(d.size_bytes as f64, lang)))
                            .font(font_reg(11.5))
                            .color(SUBTEXT),
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    draw_pill(ui, tr(lang, h_key), h_col);
                    draw_pill(ui, &d.media_label, uictx.accent);
                    if let Some(t) = live_temp {
                        draw_pill(ui, &format!("{:.0} °C", t), temp_color(t));
                    }
                    if let Some(wear) = d.wear_pct {
                        let wcol = if wear >= 85 {
                            CRIT
                        } else if wear >= 60 {
                            WARN
                        } else {
                            OK
                        };
                        draw_pill(
                            ui,
                            &format!("{}: {}%", tr(lang, "disk_wear_lbl"), wear),
                            wcol,
                        );
                    }
                });
            });
        }
    });
}

fn draw_space_analyzer(
    ui: &mut Ui,
    snap: &TelemetrySnapshot,
    state: &mut PagesState,
    uictx: &mut UiCtx<'_>,
) {
    let lang = uictx.lang;
    let accent = uictx.accent;
    section_header(ui, tr(lang, "disk_space_sec"), uictx.anim, 3);

    if state.space_drive.is_empty() {
        if let Some(first) = snap.parts.first() {
            state.space_drive = first.mount.clone();
        }
    }

    let is_scanning = state.space_scanning.load(Ordering::Relaxed);
    if is_scanning {
        ui.ctx().request_repaint_after(Duration::from_millis(200));
    }

    card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(
            RichText::new(tr(lang, "disk_space_sub"))
                .font(font_reg(11.5))
                .color(SUBTEXT),
        );
        ui.add_space(10.0);

        ui.horizontal_wrapped(|ui| {
            for vol in &snap.parts {
                let active = state.space_drive == vol.mount;
                if chip_button(ui, &vol.mount, active, accent).clicked() && !is_scanning {
                    state.space_drive = vol.mount.clone();
                }
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if is_scanning {
                    if styled_button(
                        ui,
                        tr(lang, "disk_space_btn_stop"),
                        ButtonStyle::secondary(30.0).width(118.0).hover(CRIT),
                    )
                    .clicked()
                    {
                        state.space_cancel.store(true, Ordering::SeqCst);
                    }
                } else if styled_button(
                    ui,
                    tr(lang, "disk_space_btn_scan"),
                    ButtonStyle::primary(accent, 30.0)
                        .width(148.0)
                        .enabled(!state.space_drive.is_empty()),
                )
                .clicked()
                {
                    start_space_scan(state, ui.ctx().clone());
                }
            });
        });

        ui.add_space(10.0);

        let prog_snap = state.space_progress.lock().clone();

        if is_scanning {
            uictx.anim.any_animating = true;
            draw_space_scan_progress(ui, &state.space_drive, prog_snap.as_ref(), lang, accent);
            ui.add_space(8.0);
        }

        match prog_snap.as_ref() {
            Some(p) if !p.top_items.is_empty() => {
                draw_space_top_items(ui, snap, p, lang, accent);
            }
            _ if !is_scanning => {
                ui.label(
                    RichText::new(tr(lang, "disk_space_empty"))
                        .font(font_reg(11.5))
                        .color(DIM),
                );
            }
            _ => {}
        }
    });
}

fn start_space_scan(state: &mut PagesState, ctx: egui::Context) {
    let target_drive = state.space_drive.clone();
    state.space_cancel.store(false, Ordering::SeqCst);
    state.space_scanning.store(true, Ordering::SeqCst);
    *state.space_progress.lock() = Some(SpaceScanProgress {
        drive: target_drive.clone(),
        ..Default::default()
    });
    let scan_flag = Arc::clone(&state.space_scanning);
    let cancel_flag = Arc::clone(&state.space_cancel);
    let prog_ref = Arc::clone(&state.space_progress);
    std::thread::Builder::new()
        .name("aether-space-scan".into())
        .spawn(move || {
            run_drive_space_scan(&target_drive, &cancel_flag, &prog_ref, &ctx);
            scan_flag.store(false, Ordering::SeqCst);
            ctx.request_repaint();
        })
        .ok();
}

fn draw_space_scan_progress(
    ui: &mut Ui,
    drive: &str,
    prog: Option<&SpaceScanProgress>,
    lang: crate::config::Lang,
    accent: Color32,
) {
    let (done_t, total_t, files_n, bytes_n, cur_dir) = prog
        .map(|p| {
            (
                p.done_targets,
                p.total_targets,
                p.scanned_files,
                p.scanned_bytes,
                p.current_folder.as_str(),
            )
        })
        .unwrap_or((0, 0, 0, 0, ""));

    let frac = if total_t > 0 {
        (done_t as f32 / total_t as f32).clamp(0.03, 0.99)
    } else {
        0.06
    };
    let pct_num = (frac * 100.0).round() as u32;

    ui.horizontal(|ui| {
        ui.label(
            RichText::new(format!(
                "{} {}  ·  {} / {} {}  ·  {} {}  ·  {}",
                tr(lang, "disk_space_scanning"),
                drive,
                done_t,
                total_t,
                tr(lang, "disk_space_folders"),
                fmt_u64_commas(files_n),
                tr(lang, "disk_space_files"),
                hb_lang(bytes_n as f64, lang),
            ))
            .font(font_bold(11.5))
            .color(TEXT),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                RichText::new(format!("{}%", pct_num))
                    .font(font_bold(11.5))
                    .color(accent),
            );
        });
    });
    ui.add_space(6.0);

    let bar_w = ui.available_width();
    let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, 8.0), Sense::hover());
    ui.painter()
        .rect_filled(bar_rect, Rounding::same(4.0), LINE);
    let fill_w = (bar_rect.width() * frac).max(8.0);
    let fill_rect = egui::Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, bar_rect.height()));
    ui.painter()
        .rect_filled(fill_rect, Rounding::same(4.0), accent);

    // Sliding highlight inside the progress bar so large folders (e.g. WinSxS) still show live motion
    let t = ui.input(|i| i.time) as f32;
    let pulse_x = bar_rect.left() + ((t * 0.55) % 1.0) * (fill_w - 28.0).max(1.0);
    let pulse_w = 28.0_f32.min(fill_w);
    let pulse_rect = egui::Rect::from_min_size(
        Pos2::new(pulse_x, bar_rect.top()),
        Vec2::new(pulse_w, bar_rect.height()),
    );
    ui.painter().rect_filled(
        pulse_rect,
        Rounding::same(4.0),
        blend_color(accent, Color32::WHITE, 0.35),
    );

    if !cur_dir.is_empty() {
        ui.add_space(4.0);
        ui.label(RichText::new(cur_dir).font(font_reg(10.5)).color(DIM));
    }
}

fn draw_space_top_items(
    ui: &mut Ui,
    snap: &TelemetrySnapshot,
    prog: &SpaceScanProgress,
    lang: crate::config::Lang,
    accent: Color32,
) {
    let items = &prog.top_items;
    let drive_total = snap
        .parts
        .iter()
        .find(|v| v.mount == prog.drive)
        .map(|v| v.total.max(1))
        .unwrap_or_else(|| items.iter().map(|i| i.bytes).sum::<u64>().max(1));
    let max_item = items.first().map(|i| i.bytes.max(1)).unwrap_or(1);

    for (idx, item) in items.iter().enumerate() {
        if idx > 0 {
            ui.add_space(6.0);
        }
        let pct_drive = (item.bytes as f64 / drive_total as f64 * 100.0).clamp(0.0, 100.0);
        let rel_bar = (item.bytes as f32 / max_item as f32).clamp(0.03, 1.0);
        ui.horizontal(|ui| {
            let lbl_resp = ui.add_sized(
                [225.0, 22.0],
                egui::Label::new(RichText::new(&item.label).font(font_bold(11.5)).color(TEXT))
                    .truncate(),
            );
            attach_dark_tooltip(lbl_resp, &item.path);

            let bar_w = (ui.available_width() - 178.0).max(48.0);
            let (r, _) = ui.allocate_exact_size(Vec2::new(bar_w, 18.0), Sense::hover());
            let track = egui::Rect::from_center_size(r.center(), Vec2::new(bar_w, 8.0));
            ui.painter().rect_filled(track, Rounding::same(4.0), LINE);
            let fw = (track.width() * rel_bar).max(3.0);
            let bar_col = if pct_drive >= 20.0 { WARN } else { accent };
            ui.painter().rect_filled(
                egui::Rect::from_min_size(track.min, Vec2::new(fw, track.height())),
                Rounding::same(4.0),
                bar_col,
            );

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if styled_button(
                    ui,
                    tr(lang, "disk_space_open"),
                    ButtonStyle::secondary(24.0).width(68.0).text(SUBTEXT),
                )
                .clicked()
                {
                    win_sys::open_folder_in_explorer(&item.path);
                }
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!(
                        "{} ({:.1}%)",
                        hb_lang(item.bytes as f64, lang),
                        pct_drive
                    ))
                    .font(font_bold(11.0))
                    .color(SUBTEXT),
                );
            });
        });
    }
}

pub fn draw_network(
    ui: &mut Ui,
    snap: &TelemetrySnapshot,
    specs: &HardwareSpecs,
    ping_enabled: bool,
    uictx: &mut UiCtx<'_>,
) {
    let lang = uictx.lang;
    let accent = uictx.accent;
    section_header(ui, tr(lang, "net_overview"), uictx.anim, 0);

    let rate_fmt = |v: f64| hr_lang(Some(v), lang);
    let down_val = format!("↓ {}", hr_lang(snap.net_down_rate, lang));
    let up_sub = format!(
        "{}: ↑ {}",
        tr(lang, "up_short"),
        hr_lang(snap.net_up_rate, lang)
    );

    draw_panel(
        ui,
        &GraphPanel {
            title: tr(lang, "net_band"),
            badge: None,
            value: &down_val,
            sub: &up_sub,
            series: &[(&snap.hist_down, OK), (&snap.hist_up, GREEN)],
            fixed_max: None,
            delay_ms: 0.0,
            hover_fmt: Some(&rate_fmt),
        },
        uictx.anim,
    );

    ui.add_space(10.0);

    card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            let lbl_resp = ui
                .horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let r1 = ui.label(
                        RichText::new(tr(lang, "ping_label"))
                            .font(font_bold(12.5))
                            .color(TEXT),
                    );
                    let r2 = ui.label(RichText::new(" ⓘ").font(font_reg(11.0)).color(accent));
                    r1.union(r2)
                })
                .inner;
            attach_dark_tooltip(lbl_resp, tr(lang, "ping_tip"));

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if !ping_enabled {
                    draw_pill(ui, tr(lang, "set_ping_disabled"), DIM);
                } else {
                    match (snap.ping_ms, snap.ping_checked) {
                        (Some(ms), _) => {
                            let (txt, col) = ping_badge(ms, lang);
                            draw_pill(ui, &txt, col);
                        }
                        (None, true) => draw_pill(ui, tr(lang, "ping_offline"), CRIT),
                        (None, false) => draw_pill(ui, tr(lang, "ping_measuring"), DIM),
                    }
                }
            });
        });
    });

    ui.add_space(10.0);

    let rows = vec![
        TableRow::plain(tr(lang, "hostname"), specs.hostname.clone(), None),
        TableRow::plain(
            tr(lang, "tot_rec"),
            hb_lang(snap.net_bytes_recv as f64, lang),
            None,
        ),
        TableRow::plain(
            tr(lang, "tot_sent"),
            hb_lang(snap.net_bytes_sent as f64, lang),
            None,
        ),
        TableRow::plain(
            tr(lang, "pkts_io"),
            format!(
                "{} / {}",
                fmt_u64_commas(snap.net_pkts_recv),
                fmt_u64_commas(snap.net_pkts_sent)
            ),
            None,
        ),
    ];
    draw_table(ui, "net_tbl", &rows, lang, accent, uictx.anim, 80.0);

    ui.add_space(8.0);
    section_header(ui, tr(lang, "active_interfaces"), uictx.anim, 1);

    let nic_rows: Vec<(String, String)> = snap
        .nic_info
        .iter()
        .map(|(name, (ip, _speed))| {
            let (dn, up) = snap
                .nic_rates
                .get(name)
                .map(|&(d, u)| (Some(d), Some(u)))
                .unwrap_or((None, None));
            (
                name.clone(),
                format!(
                    "IP: {}  ·  ↓ {}  ↑ {}",
                    ip,
                    hr_lang(dn, lang),
                    hr_lang(up, lang)
                ),
            )
        })
        .collect();

    let nic_table_rows: Vec<TableRow<'_>> = nic_rows
        .iter()
        .map(|(k, v)| TableRow::plain(k.as_str(), v.clone(), None))
        .collect();

    draw_table(
        ui,
        "net_nics_tbl",
        &nic_table_rows,
        lang,
        accent,
        uictx.anim,
        140.0,
    );
}

pub fn draw_sensors(ui: &mut Ui, snap: &TelemetrySnapshot, uictx: &mut UiCtx<'_>) {
    let lang = uictx.lang;
    let accent = uictx.accent;
    let unit_rpm = tr(lang, "unit_rpm");
    let unit_w = tr(lang, "unit_watt");

    if !snap.gpus.is_empty() {
        section_header(ui, tr(lang, "gpu_live_sec"), uictx.anim, 0);
        for (idx, gpu) in snap.gpus.iter().enumerate() {
            card_frame().show(ui, |ui| {
                ui.set_min_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(&gpu.name).font(font_bold(13.5)).color(TEXT));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(p) = gpu.power_w {
                            draw_pill(ui, &format!("{:.1} {}", p, unit_w), OK);
                        }
                        if let Some(t) = gpu.temp_c {
                            let (bt, bc) = temp_badge(t, lang);
                            draw_pill(ui, &format!("{} · {:.1} °C", bt, t), bc);
                        }
                    });
                });
                ui.add_space(10.0);

                if let Some(u) = gpu.util_pct {
                    let id = format!("sens_gpu_load_{}", idx);
                    draw_bar_row(
                        ui,
                        &BarRow {
                            id: &id,
                            label: tr(lang, "gpu_load_label"),
                            label_w: 145.0,
                            pct: u,
                            sub: None,
                            delay_ms: 40.0,
                        },
                        uictx.anim,
                    );
                    ui.add_space(6.0);
                }

                if gpu.vram_total > 0 {
                    let vpct = (gpu.vram_used as f64 / gpu.vram_total as f64) * 100.0;
                    let sub = format!(
                        "{} / {}",
                        hb_lang(gpu.vram_used as f64, lang),
                        hb_lang(gpu.vram_total as f64, lang)
                    );
                    let id = format!("sens_gpu_vram_{}", idx);
                    draw_bar_row(
                        ui,
                        &BarRow {
                            id: &id,
                            label: tr(lang, "gpu_vram_label"),
                            label_w: 145.0,
                            pct: vpct,
                            sub: Some(&sub),
                            delay_ms: 65.0,
                        },
                        uictx.anim,
                    );
                }

                if let Some(f) = gpu.fan_pct {
                    ui.add_space(6.0);
                    let id = format!("sens_gpu_fan_{}", idx);
                    draw_bar_row(
                        ui,
                        &BarRow {
                            id: &id,
                            label: tr(lang, "gpu_fan_label"),
                            label_w: 145.0,
                            pct: f,
                            sub: None,
                            delay_ms: 90.0,
                        },
                        uictx.anim,
                    );
                }
            });
            ui.add_space(8.0);
        }
    }

    section_header(ui, tr(lang, "hw_temps"), uictx.anim, 1);

    let temp_owned: Vec<(String, String, Option<Color32>)> = if snap.temps.is_empty() {
        vec![(
            tr(lang, "sensors_status").to_string(),
            tr(lang, "sensors_inactive").to_string(),
            None,
        )]
    } else {
        snap.temps
            .iter()
            .map(|(k, &v)| (k.clone(), format!("{:.1} °C", v), Some(temp_color(v))))
            .collect()
    };
    let temp_rows: Vec<TableRow<'_>> = temp_owned
        .iter()
        .map(|(k, v, col)| TableRow {
            key: k.as_str(),
            value: v.clone(),
            tip_key: None,
            value_color: *col,
        })
        .collect();
    draw_table(
        ui,
        "sens_temps_tbl",
        &temp_rows,
        lang,
        accent,
        uictx.anim,
        40.0,
    );

    if !snap.temps.is_empty() && best_cpu_temp(&snap.temps).is_none() {
        ui.add_space(6.0);
        ui.label(
            RichText::new(tr(lang, "sensors_cpu_hint"))
                .font(font_reg(11.0))
                .color(DIM),
        );
    }

    ui.add_space(8.0);
    section_header(ui, tr(lang, "fans_power"), uictx.anim, 2);

    let mut misc_owned: Vec<(String, String)> = Vec::new();
    let has_gpu_fans = snap.gpus.iter().any(|g| g.fan_pct.is_some());
    if snap.fans.is_empty() && !has_gpu_fans {
        misc_owned.push((
            tr(lang, "fans_label").to_string(),
            tr(lang, "fans_inactive").to_string(),
        ));
    } else {
        for (name, &rpm) in &snap.fans {
            misc_owned.push((name.clone(), format!("{:.0} {}", rpm, unit_rpm)));
        }
        for g in &snap.gpus {
            if let Some(pct) = g.fan_pct {
                misc_owned.push((
                    format!("{} — {}", g.name, tr(lang, "fans_label")),
                    format!("{:.0}%", pct),
                ));
            }
        }
    }
    for (name, &w) in &snap.power {
        misc_owned.push((name.clone(), format!("{:.1} {}", w, unit_w)));
    }
    for g in &snap.gpus {
        if let Some(w) = g.power_w {
            misc_owned.push((
                format!("{} — {}", g.name, tr(lang, "gpu_power_label")),
                format!("{:.1} {}", w, unit_w),
            ));
        }
    }

    let bat_str = match snap.battery {
        Some(ref b) => format!(
            "{:.0}% ({})",
            b.percent,
            if b.charging {
                tr(lang, "charging")
            } else {
                tr(lang, "discharging")
            }
        ),
        None => tr(lang, "no_battery").to_string(),
    };
    misc_owned.push((tr(lang, "battery_status").to_string(), bat_str));

    let misc_rows: Vec<TableRow<'_>> = misc_owned
        .iter()
        .map(|(k, v)| TableRow::plain(k.as_str(), v.clone(), None))
        .collect();
    draw_table(
        ui,
        "sens_misc_tbl",
        &misc_rows,
        lang,
        accent,
        uictx.anim,
        110.0,
    );
}
