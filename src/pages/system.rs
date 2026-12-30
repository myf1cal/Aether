use super::{PagesState, UiCtx};
use crate::benchmark::BenchEntry;
use crate::config::{
    fmt_freq_mhz, fmt_pts, fmt_threads_count, tr, Lang, BORDER, CARD, CRIT, DIM, OK, SUBTEXT, TEXT,
    WARN,
};
use crate::sensors::{
    fmt_up_sec_lang, hb_lang, HardwareSpecs, TelemetryService, TelemetrySnapshot,
};
use crate::storage::{clean_disk_junk, scan_disk_junk, DiskCleanSelection};
use crate::widgets::{
    attach_dark_tooltip, card_frame, chip_button, draw_pill, draw_table, font_bold, font_reg,
    section_header, styled_button, ButtonStyle, TableRow,
};
use crate::win_sys::{self, PowerPlan};
use egui::{Align, Color32, Layout, RichText, Rounding, Sense, Stroke, Ui, Vec2};
use std::sync::Arc;
use std::time::{Duration, Instant};
fn fmt_gpu_with_vram(specs: &HardwareSpecs, lang: Lang) -> String {
    if specs.gpu.is_empty() {
        return tr(lang, "unknown").to_string();
    }
    if specs.gpu_vram_bytes > 0 {
        let gb = specs.gpu_vram_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
        let unit = if lang == Lang::RU { "ГБ" } else { "GB" };
        format!(
            "{} ({:.0} {} {})",
            specs.gpu,
            gb,
            unit,
            tr(lang, "gpu_vram_short")
        )
    } else {
        specs.gpu.clone()
    }
}

fn fmt_os_localized(os_name: &str, lang: Lang) -> String {
    if lang == Lang::RU {
        os_name.replace("(Build ", &format!("({} ", tr(lang, "os_build_word")))
    } else {
        os_name.to_string()
    }
}

fn build_pc_summary_report(
    specs: &HardwareSpecs,
    latest_bench: Option<&BenchEntry>,
    lang: Lang,
) -> String {
    let unk = tr(lang, "unknown");
    let cpu = if specs.cpu_model.is_empty() {
        unk
    } else {
        &specs.cpu_model
    };
    let gpu = fmt_gpu_with_vram(specs, lang);
    let mobo = if specs.mobo.is_empty() {
        unk
    } else {
        &specs.mobo
    };
    let bios = if specs.bios.is_empty() {
        unk
    } else {
        &specs.bios
    };
    let ram = match specs.ram_speed_mhz {
        Some(mhz) => format!(
            "{} · {}",
            hb_lang(specs.ram_total as f64, lang),
            fmt_freq_mhz(mhz as f64, lang)
        ),
        None => hb_lang(specs.ram_total as f64, lang),
    };
    let drives: Vec<String> = specs
        .drives
        .iter()
        .map(|(m, sz)| format!("{} ({})", m, hb_lang(*sz as f64, lang)))
        .collect();

    let mut lines = vec![
        format!("=== Aether — {} ===", specs.hostname),
        format!(
            "{}: {} ({} / {})",
            tr(lang, "cpu_model"),
            cpu,
            specs.phys_cores,
            specs.logical_threads
        ),
        format!("{}: {}", tr(lang, "gpu_model"), gpu),
        format!("{}: {}", tr(lang, "tot_mem"), ram),
        format!("{}: {} (BIOS: {})", tr(lang, "mobo_model"), mobo, bios),
        format!(
            "{}: {} ({})",
            tr(lang, "os_name"),
            fmt_os_localized(&specs.os_name, lang),
            specs.arch
        ),
    ];
    if !drives.is_empty() {
        lines.push(format!(
            "{}: {}",
            tr(lang, "storage_list"),
            drives.join(" · ")
        ));
    }
    if !specs.display_res.is_empty() {
        lines.push(format!(
            "{}: {}",
            tr(lang, "display_res"),
            specs.display_res
        ));
    }
    if let Some(b) = latest_bench {
        let cpu_s = if lang == Lang::RU { "ЦП" } else { "CPU" };
        lines.push(format!(
            "{} ({}): {} ({} {} / GPU {} / {} {} / {} {})",
            tr(lang, "bench_report_title"),
            b.date,
            fmt_pts(b.overall, lang),
            cpu_s,
            b.cpu,
            b.gpu,
            tr(lang, "bench_lbl_ram"),
            b.ram,
            tr(lang, "bench_lbl_disk"),
            b.disk
        ));
    }
    lines.join("\n")
}

pub fn draw_system(
    ui: &mut Ui,
    snap: &TelemetrySnapshot,
    state: &mut PagesState,
    specs: &HardwareSpecs,
    telemetry: &TelemetryService,
    uictx: &mut UiCtx<'_>,
) {
    let lang = uictx.lang;
    let accent = uictx.accent;
    if let Some(freed) = state.disk_freed_result.lock().take() {
        state.disk_freed_bytes = freed;
        state.disk_done_until = Some(Instant::now() + Duration::from_secs(4));
    }

    let now = Instant::now();
    let trim_on_cooldown = state.trim_cooldown_until.map(|u| now < u).unwrap_or(false);
    let disk_cleaning = *state.disk_cleaning.lock();
    let disk_done_active = state.disk_done_until.map(|u| now < u).unwrap_or(false);
    let reset_done_active = state.reset_done_until.map(|u| now < u).unwrap_or(false);
    let copy_done_active = state.copy_done_until.map(|u| now < u).unwrap_or(false);

    if trim_on_cooldown
        || disk_cleaning
        || disk_done_active
        || reset_done_active
        || copy_done_active
    {
        ui.ctx().request_repaint_after(Duration::from_millis(200));
    }

    section_header(ui, tr(lang, "quick_tools"), uictx.anim, 0);

    card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());

        ui.columns(2, |cols| {
            cols[0].spacing_mut().item_spacing.y = 8.0;
            cols[1].spacing_mut().item_spacing.y = 8.0;

            let trim_txt = if trim_on_cooldown {
                format!(
                    "✓ {}: {}",
                    tr(lang, "btn_trim_done"),
                    hb_lang(state.trim_freed_bytes as f64, lang)
                )
            } else {
                format!("{}  ⓘ", tr(lang, "btn_trim_ram"))
            };
            let trim_resp = styled_button(
                &mut cols[0],
                &trim_txt,
                ButtonStyle::primary(accent, 36.0).enabled(!trim_on_cooldown),
            );
            let clicked_trim = trim_resp.clicked();
            attach_dark_tooltip(trim_resp, tr(lang, "btn_trim_tip"));
            if clicked_trim {
                let freed = win_sys::empty_all_working_sets();
                state.trim_freed_bytes = freed;
                state.trim_cooldown_until = Some(Instant::now() + Duration::from_secs(5));
            }

            let disk_txt = if disk_cleaning {
                tr(lang, "btn_cleaning_disk").to_string()
            } else if disk_done_active {
                format!(
                    "✓ {}: {}",
                    tr(lang, "btn_trim_done"),
                    hb_lang(state.disk_freed_bytes as f64, lang)
                )
            } else {
                format!("{}  ⓘ", tr(lang, "btn_clean_disk"))
            };
            let disk_resp = styled_button(
                &mut cols[1],
                &disk_txt,
                ButtonStyle::secondary(36.0)
                    .hover(accent)
                    .enabled(!disk_cleaning),
            );
            let clicked_disk = disk_resp.clicked();
            attach_dark_tooltip(disk_resp, tr(lang, "btn_clean_disk_tip"));
            if clicked_disk {
                state.cleanup_modal.open = true;
                state.cleanup_modal.scanning = true;
                state.cleanup_modal.selection = DiskCleanSelection::default();
                *state.cleanup_modal.sizes.lock() = None;
                let sizes_ref = Arc::clone(&state.cleanup_modal.sizes);
                let ctx = cols[1].ctx().clone();
                std::thread::Builder::new()
                    .name("aether-disk-scan".into())
                    .spawn(move || {
                        let sz = scan_disk_junk();
                        *sizes_ref.lock() = Some(sz);
                        ctx.request_repaint();
                    })
                    .ok();
            }

            let reset_txt = if reset_done_active {
                format!("✓ {}", tr(lang, "btn_reset_done"))
            } else {
                tr(lang, "btn_reset_graphs").to_string()
            };
            if styled_button(&mut cols[0], &reset_txt, ButtonStyle::secondary(36.0)).clicked() {
                telemetry.reset_history();
                state.reset_done_until = Some(Instant::now() + Duration::from_millis(1800));
            }

            let copy_txt = if copy_done_active {
                format!("✓ {}", tr(lang, "btn_copied"))
            } else {
                format!("{}  ⓘ", tr(lang, "btn_copy_specs"))
            };
            let copy_resp = styled_button(&mut cols[1], &copy_txt, ButtonStyle::secondary(36.0));
            let clicked_copy = copy_resp.clicked();
            attach_dark_tooltip(copy_resp, tr(lang, "btn_copy_tip"));
            if clicked_copy {
                let latest = state.bench.lock().history.first().cloned();
                let report = build_pc_summary_report(specs, latest.as_ref(), lang);
                cols[1].ctx().copy_text(report);
                state.copy_done_until = Some(Instant::now() + Duration::from_millis(2000));
            }
        });
    });

    ui.add_space(8.0);
    section_header(ui, tr(lang, "power_plan_sec"), uictx.anim, 1);

    card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal_wrapped(|ui| {
            let plans = [
                (PowerPlan::PowerSaver, tr(lang, "pwr_saver")),
                (PowerPlan::Balanced, tr(lang, "pwr_balanced")),
                (PowerPlan::HighPerformance, tr(lang, "pwr_high")),
            ];
            for (plan, label) in plans {
                let is_cur = snap.power_plan == plan;
                if chip_button(ui, label, is_cur, accent).clicked()
                    && !is_cur
                    && win_sys::set_power_plan(plan)
                {
                    telemetry.set_power_plan_cached(plan);
                }
            }
            if snap.power_plan == PowerPlan::Custom {
                draw_pill(ui, tr(lang, "pwr_custom"), OK);
            }
        });
    });

    ui.add_space(8.0);
    section_header(ui, tr(lang, "sys_specs"), uictx.anim, 2);

    let unk = tr(lang, "unknown");
    let mem_str = match specs.ram_speed_mhz {
        Some(mhz) => format!(
            "{}  ·  {}",
            hb_lang(specs.ram_total as f64, lang),
            fmt_freq_mhz(mhz as f64, lang)
        ),
        None => hb_lang(specs.ram_total as f64, lang),
    };

    let drives_str = specs
        .drives
        .iter()
        .map(|(m, sz)| format!("{} ({})", m, hb_lang(*sz as f64, lang)))
        .collect::<Vec<_>>()
        .join("  ·  ");

    let mut hw_rows = vec![
        TableRow::plain(
            tr(lang, "cpu_model"),
            if specs.cpu_model.is_empty() {
                unk.to_string()
            } else {
                specs.cpu_model.clone()
            },
            None,
        ),
        TableRow::plain(
            tr(lang, "logical_threads"),
            format!(
                "{} / {}  ({})",
                specs.phys_cores,
                specs.logical_threads,
                fmt_threads_count(lang, specs.logical_threads)
            ),
            None,
        ),
        TableRow::plain(tr(lang, "gpu_model"), fmt_gpu_with_vram(specs, lang), None),
        TableRow::plain(
            tr(lang, "mobo_model"),
            if specs.mobo.is_empty() {
                unk.to_string()
            } else {
                specs.mobo.clone()
            },
            None,
        ),
        TableRow::plain(
            tr(lang, "bios_ver"),
            if specs.bios.is_empty() {
                unk.to_string()
            } else {
                specs.bios.clone()
            },
            None,
        ),
        TableRow::plain(tr(lang, "tot_mem"), mem_str, None),
    ];
    if !drives_str.is_empty() {
        hw_rows.push(TableRow::plain(tr(lang, "storage_list"), drives_str, None));
    }
    if !specs.display_res.is_empty() {
        hw_rows.push(TableRow::plain(
            tr(lang, "display_res"),
            specs.display_res.clone(),
            None,
        ));
    }
    draw_table(ui, "sys_hw_tbl", &hw_rows, lang, accent, uictx.anim, 60.0);

    ui.add_space(8.0);
    section_header(ui, tr(lang, "os_specs"), uictx.anim, 3);

    let os_rows = vec![
        TableRow::plain(tr(lang, "hostname"), specs.hostname.clone(), None),
        TableRow::plain(
            tr(lang, "os_name"),
            fmt_os_localized(&specs.os_name, lang),
            None,
        ),
        TableRow::plain(tr(lang, "arch"), specs.arch.clone(), None),
        TableRow::plain(tr(lang, "boot_time"), specs.boot_time_str.clone(), None),
        TableRow::plain(
            tr(lang, "sys_uptime"),
            fmt_up_sec_lang(win_sys::system_uptime_secs(), lang),
            Some("sys_uptime_tip"),
        ),
    ];
    draw_table(ui, "sys_os_tbl", &os_rows, lang, accent, uictx.anim, 130.0);
}

pub fn draw_disk_cleanup_modal(
    ctx: &egui::Context,
    state: &mut PagesState,
    lang: Lang,
    accent: Color32,
) {
    if !state.cleanup_modal.open {
        return;
    }
    let scanned = state.cleanup_modal.sizes.lock().clone();
    if scanned.is_some() {
        state.cleanup_modal.scanning = false;
    }

    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("disk_clean_backdrop"))
        .fixed_pos(screen.min)
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            let (_r, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(screen, Rounding::ZERO, Color32::from_black_alpha(155));
            if resp.clicked() {
                state.cleanup_modal.open = false;
            }
        });

    let mut close_now = false;
    let mut run_selected = None;

    egui::Window::new("disk_cleanup_modal")
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .fixed_size(Vec2::new(465.0, 305.0))
        .order(egui::Order::Foreground)
        .frame(
            egui::Frame::none()
                .fill(CARD)
                .rounding(Rounding::same(16.0))
                .stroke(Stroke::new(1.0_f32, BORDER))
                .inner_margin(egui::Margin::same(20.0)),
        )
        .show(ctx, |ui| {
            ui.label(
                RichText::new(tr(lang, "clean_modal_title"))
                    .font(font_bold(15.5))
                    .color(TEXT),
            );
            ui.add_space(3.0);
            let sub = if scanned.is_some() {
                tr(lang, "clean_modal_ready")
            } else {
                tr(lang, "clean_modal_sub")
            };
            ui.label(RichText::new(sub).font(font_reg(11.5)).color(SUBTEXT));
            ui.add_space(14.0);

            let sel = &mut state.cleanup_modal.selection;
            {
                let v = ui.visuals_mut();
                v.selection.bg_fill = accent;
                v.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
                v.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, accent);
            }

            let row_cb =
                |ui: &mut Ui, checked: &mut bool, label: &str, col: Color32, sz: Option<u64>| {
                    ui.horizontal(|ui| {
                        ui.checkbox(
                            checked,
                            RichText::new(label).font(font_reg(12.5)).color(col),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let sz_str = sz
                                .map(|b| hb_lang(b as f64, lang))
                                .unwrap_or_else(|| "...".to_string());
                            ui.label(RichText::new(sz_str).font(font_bold(11.5)).color(DIM));
                        });
                    });
                    ui.add_space(7.0);
                };

            row_cb(
                ui,
                &mut sel.temp,
                tr(lang, "clean_cat_temp"),
                TEXT,
                scanned.as_ref().map(|s| s.temp),
            );
            row_cb(
                ui,
                &mut sel.cache,
                tr(lang, "clean_cat_cache"),
                TEXT,
                scanned.as_ref().map(|s| s.cache),
            );
            row_cb(
                ui,
                &mut sel.recycle,
                tr(lang, "clean_cat_recycle"),
                WARN,
                scanned.as_ref().map(|s| s.recycle),
            );
            row_cb(
                ui,
                &mut sel.downloads,
                tr(lang, "clean_cat_downloads"),
                CRIT,
                scanned.as_ref().map(|s| s.downloads),
            );

            ui.add_space(12.0);

            let any_selected = sel.temp || sel.cache || sel.recycle || sel.downloads;
            let total_sel = scanned
                .as_ref()
                .map(|s| {
                    (if sel.temp { s.temp } else { 0 })
                        + (if sel.cache { s.cache } else { 0 })
                        + (if sel.recycle { s.recycle } else { 0 })
                        + (if sel.downloads { s.downloads } else { 0 })
                })
                .unwrap_or(0);

            let confirm_txt = if any_selected && scanned.is_some() {
                format!(
                    "{} ({})",
                    tr(lang, "clean_btn_confirm"),
                    hb_lang(total_sel as f64, lang)
                )
            } else {
                tr(lang, "clean_btn_confirm").to_string()
            };

            ui.horizontal(|ui| {
                let cancel_w = 104.0;
                let ok_w = (ui.available_width() - cancel_w - 8.0).max(150.0);

                if styled_button(
                    ui,
                    &confirm_txt,
                    ButtonStyle::primary(accent, 36.0)
                        .width(ok_w)
                        .enabled(any_selected),
                )
                .clicked()
                {
                    run_selected = Some(*sel);
                    close_now = true;
                }

                if styled_button(
                    ui,
                    tr(lang, "clean_btn_cancel"),
                    ButtonStyle::secondary(36.0)
                        .width(cancel_w)
                        .hover(CRIT)
                        .text(SUBTEXT),
                )
                .clicked()
                {
                    close_now = true;
                }
            });
        });

    if close_now {
        state.cleanup_modal.open = false;
    }

    if let Some(sel) = run_selected {
        *state.disk_cleaning.lock() = true;
        let cleaning_ref = Arc::clone(&state.disk_cleaning);
        let result_ref = Arc::clone(&state.disk_freed_result);
        let ctx_clone = ctx.clone();
        std::thread::Builder::new()
            .name("aether-disk-clean".into())
            .spawn(move || {
                let freed = clean_disk_junk(sel);
                *result_ref.lock() = Some(freed);
                *cleaning_ref.lock() = false;
                ctx_clone.request_repaint();
            })
            .ok();
    }
}
