use super::{PagesState, UiCtx};
use crate::benchmark::{
    analyze_bench_history, clear_bench_history, start_full_benchmark, BenchEntry,
};
use crate::config::{fmt_pts, fmt_runs_count, tr, Lang, CRIT, DIM, GREEN, LINE, OK, SUBTEXT, TEXT};
use crate::sensors::{fmt_u64_commas, HardwareSpecs};
use crate::widgets::{
    card_frame, draw_pill, font_bold, font_reg, section_header, styled_button, ButtonStyle,
};
use egui::{Align, Color32, Layout, RichText, Rounding, Sense, Ui, Vec2};
use std::sync::Arc;
use std::time::Instant;
fn calc_diff(cur: f64, baseline: f64) -> Option<(String, Color32)> {
    if baseline <= 0.0 {
        return None;
    }
    let diff_pct = ((cur - baseline) / baseline) * 100.0;
    if diff_pct.abs() < 0.2 {
        Some(("0.0%".to_string(), DIM))
    } else if diff_pct > 0.0 {
        Some((format!("+{:.1}%", diff_pct), GREEN))
    } else {
        Some((format!("{:.1}%", diff_pct), CRIT))
    }
}

fn fmt_bench_cpu_detail(item: &BenchEntry, lang: Lang) -> String {
    match (lang, item.cpu_kops) {
        (Lang::RU, Some(kops)) => format!("{:.1} тыс. опер./с", kops),
        _ => item.cpu_detail.clone(),
    }
}

fn fmt_bench_ram_detail(item: &BenchEntry, lang: Lang) -> String {
    match (lang, item.ram_gbs) {
        (Lang::RU, Some(gbs)) => format!("{:.2} ГБ/с", gbs),
        _ => item.ram_detail.clone(),
    }
}

fn fmt_bench_disk_detail(item: &BenchEntry, lang: Lang) -> String {
    match (lang, item.disk_read, item.disk_write) {
        (Lang::RU, Some(r), Some(w)) => format!("Чтение: {:.0} МБ/с · Запись: {:.0} МБ/с", r, w),
        (Lang::EN, Some(r), Some(w)) => format!("Read: {:.0} MB/s · Write: {:.0} MB/s", r, w),
        _ => item.disk_detail.clone(),
    }
}

fn fmt_bench_gpu_detail(item: &BenchEntry, lang: Lang) -> String {
    match (lang, item.gpu_fps) {
        (Lang::RU, Some(fps)) => format!("{:.0} кадр/с (OpenGL)", fps),
        _ => item.gpu_detail.clone(),
    }
}

pub fn draw_benchmark(
    ui: &mut Ui,
    state: &mut PagesState,
    specs: &HardwareSpecs,
    uictx: &mut UiCtx<'_>,
) {
    let lang = uictx.lang;
    let accent = uictx.accent;
    let bench_snap = state.bench.lock().clone();

    let dt = ui.input(|i| i.stable_dt);
    let mut rem_sec = 0.0_f32;
    if bench_snap.running {
        uictx.anim.any_animating = true;
        let elapsed = state
            .bench_started_at
            .map(|t| t.elapsed().as_secs_f32())
            .unwrap_or(0.0);
        rem_sec = (6.8 - elapsed).max(0.2);

        if state.bench_cur_prog < bench_snap.target_prog {
            let step = (bench_snap.target_prog - state.bench_cur_prog) * (4.5 * dt) + 0.07 * dt;
            state.bench_cur_prog = (state.bench_cur_prog + step).min(0.99);
        } else {
            state.bench_cur_prog = (state.bench_cur_prog + 0.045 * dt).min(0.99);
        }
    } else if bench_snap.target_prog >= 1.0 {
        state.bench_cur_prog = 1.0;
    } else if bench_snap.target_prog == 0.0 {
        state.bench_cur_prog = 0.0;
    }

    let stats = analyze_bench_history(&bench_snap.history);
    let avg_word = tr(lang, "bench_word_avg");
    let best_word = tr(lang, "bench_word_best");
    let vs_avg = tr(lang, "bench_vs_avg");
    let sec_w = tr(lang, "bench_word_sec");
    let left_w = tr(lang, "bench_word_left");

    section_header(ui, tr(lang, "bench_title"), uictx.anim, 0);

    card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());

        ui.horizontal(|ui| {
            let status_txt = if let Some(ref err) = bench_snap.error {
                format!("{}: {}", tr(lang, "err_prefix"), err)
            } else if bench_snap.running {
                format!(
                    "{}  ·  ~{:.1}{} {}",
                    tr(lang, bench_snap.status_key),
                    rem_sec,
                    sec_w,
                    left_w
                )
            } else {
                tr(lang, bench_snap.status_key).to_string()
            };

            ui.label(RichText::new(status_txt).font(font_bold(12.5)).color(TEXT));

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let (Some(latest), Some(ref st)) = (bench_snap.history.first(), &stats) {
                    if let Some((d_txt, d_col)) = calc_diff(latest.overall as f64, st.avg_overall) {
                        draw_pill(ui, &format!("{} {}", d_txt, vs_avg), d_col);
                    }
                    ui.label(
                        RichText::new(fmt_pts(latest.overall, lang))
                            .font(font_bold(19.0))
                            .color(accent),
                    );
                }
            });
        });

        ui.add_space(10.0);

        let bar_w = ui.available_width();
        let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, 9.0), Sense::hover());
        ui.painter()
            .rect_filled(bar_rect, Rounding::same(4.5), LINE);
        let fill_w = (bar_rect.width() * state.bench_cur_prog.clamp(0.0, 1.0)).max(0.0);
        if fill_w > 0.5 {
            let fill =
                egui::Rect::from_min_size(bar_rect.min, Vec2::new(fill_w, bar_rect.height()));
            ui.painter().rect_filled(fill, Rounding::same(4.5), accent);
        }

        ui.add_space(12.0);

        ui.horizontal(|ui| {
            let clear_w = 152.0;
            let run_w = (ui.available_width() - clear_w - 8.0).max(160.0);
            let run_label = if bench_snap.running {
                format!(
                    "{} ({:.1}{})",
                    tr(lang, "btn_running_bench"),
                    rem_sec,
                    sec_w
                )
            } else {
                tr(lang, "btn_run_bench").to_string()
            };

            if styled_button(
                ui,
                &run_label,
                ButtonStyle::primary(accent, 38.0)
                    .width(run_w)
                    .enabled(!bench_snap.running),
            )
            .clicked()
            {
                state.bench_cur_prog = 0.02;
                state.bench_started_at = Some(Instant::now());
                start_full_benchmark(Arc::clone(&state.bench), specs.clone(), ui.ctx().clone());
            }

            if styled_button(
                ui,
                tr(lang, "btn_clear_bench"),
                ButtonStyle::secondary(38.0)
                    .width(clear_w)
                    .hover(CRIT)
                    .text(SUBTEXT)
                    .enabled(!bench_snap.running),
            )
            .clicked()
            {
                clear_bench_history();
                let mut s = state.bench.lock();
                s.history.clear();
                s.target_prog = 0.0;
                s.status_key = "bench_ready";
                s.error = None;
                state.bench_cur_prog = 0.0;
            }
        });
    });

    ui.add_space(8.0);
    section_header(ui, tr(lang, "bench_results"), uictx.anim, 1);

    if let (Some(latest), Some(ref st)) = (bench_snap.history.first(), &stats) {
        let runs_word = fmt_runs_count(lang, st.count);

        card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let metrics: [(&str, i64, f64, String); 5] = [
                (
                    "score_overall",
                    latest.overall,
                    st.avg_overall,
                    format!(
                        "{}: {}",
                        avg_word,
                        fmt_pts(st.avg_overall.round() as i64, lang)
                    ),
                ),
                (
                    "score_cpu",
                    latest.cpu,
                    st.avg_cpu,
                    format!(
                        "{} · {}: {}",
                        fmt_bench_cpu_detail(latest, lang),
                        avg_word,
                        fmt_pts(st.avg_cpu.round() as i64, lang)
                    ),
                ),
                (
                    "score_ram",
                    latest.ram,
                    st.avg_ram,
                    format!(
                        "{} · {}: {}",
                        fmt_bench_ram_detail(latest, lang),
                        avg_word,
                        fmt_pts(st.avg_ram.round() as i64, lang)
                    ),
                ),
                (
                    "score_disk",
                    latest.disk,
                    st.avg_disk,
                    format!(
                        "{} · {}: {}",
                        fmt_bench_disk_detail(latest, lang),
                        avg_word,
                        fmt_pts(st.avg_disk.round() as i64, lang)
                    ),
                ),
                (
                    "score_gpu",
                    latest.gpu,
                    st.avg_gpu,
                    format!(
                        "{} · {}: {}",
                        fmt_bench_gpu_detail(latest, lang),
                        avg_word,
                        fmt_pts(st.avg_gpu.round() as i64, lang)
                    ),
                ),
            ];

            egui::Grid::new("bench_res_grid")
                .num_columns(2)
                .spacing([18.0, 9.0])
                .min_col_width(155.0)
                .show(ui, |ui| {
                    for (key, score, avg_v, summary) in metrics {
                        ui.label(RichText::new(tr(lang, key)).font(font_reg(12.5)).color(DIM));
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(fmt_pts(score, lang))
                                    .font(font_bold(12.5))
                                    .color(TEXT),
                            );
                            ui.label(
                                RichText::new(format!("({})", summary))
                                    .font(font_reg(11.5))
                                    .color(SUBTEXT),
                            );
                            if let Some((d_txt, d_col)) = calc_diff(score as f64, avg_v) {
                                draw_pill(ui, &d_txt, d_col);
                            }
                        });
                        ui.end_row();
                    }
                });
        });

        ui.add_space(8.0);
        section_header(ui, tr(lang, "bench_avg_summary"), uictx.anim, 2);

        card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            let localize_metric = |raw: &str| -> String {
                if lang == Lang::RU {
                    raw.replace("kOps/s", "тыс. опер./с")
                        .replace("GB/s", "ГБ/с")
                        .replace("MB/s", "МБ/с")
                        .replace("R:", "Чтение:")
                        .replace("W:", "Запись:")
                        .replace("FPS", "кадр/с")
                } else {
                    raw.to_string()
                }
            };

            let avg_rows: [(&str, f64, f64, String); 5] = [
                ("score_overall", st.avg_overall, st.max_overall, runs_word),
                (
                    "score_cpu",
                    st.avg_cpu,
                    st.max_cpu,
                    localize_metric(&st.avg_cpu_metric),
                ),
                (
                    "score_ram",
                    st.avg_ram,
                    st.max_ram,
                    localize_metric(&st.avg_ram_metric),
                ),
                (
                    "score_disk",
                    st.avg_disk,
                    st.max_disk,
                    localize_metric(&st.avg_disk_metric),
                ),
                (
                    "score_gpu",
                    st.avg_gpu,
                    st.max_gpu,
                    localize_metric(&st.avg_gpu_metric),
                ),
            ];

            egui::Grid::new("bench_avg_grid")
                .num_columns(2)
                .spacing([18.0, 9.0])
                .min_col_width(155.0)
                .show(ui, |ui| {
                    for (key, avg_v, max_v, metric_str) in avg_rows {
                        ui.label(RichText::new(tr(lang, key)).font(font_reg(12.5)).color(DIM));
                        ui.horizontal_wrapped(|ui| {
                            ui.label(
                                RichText::new(fmt_pts(avg_v.round() as i64, lang))
                                    .font(font_bold(12.5))
                                    .color(OK),
                            );
                            let mut parts = Vec::new();
                            if !metric_str.is_empty() {
                                parts.push(metric_str);
                            }
                            parts.push(format!(
                                "{}: {}",
                                best_word,
                                fmt_pts(max_v.round() as i64, lang)
                            ));
                            ui.label(
                                RichText::new(format!("({})", parts.join("  ·  ")))
                                    .font(font_reg(11.5))
                                    .color(SUBTEXT),
                            );
                        });
                        ui.end_row();
                    }
                });
        });

        ui.add_space(8.0);
        section_header(ui, tr(lang, "bench_history"), uictx.anim, 3);

        card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            egui::Grid::new("bench_hist_grid")
                .num_columns(2)
                .spacing([18.0, 10.0])
                .min_col_width(120.0)
                .show(ui, |ui| {
                    let lbl_ov = tr(lang, "bench_lbl_overall");
                    let lbl_ram = tr(lang, "bench_lbl_ram");
                    let lbl_disk = tr(lang, "bench_lbl_disk");
                    let lbl_cpu = if lang == Lang::RU { "ЦП" } else { "CPU" };

                    for item in &bench_snap.history {
                        ui.label(RichText::new(&item.date).font(font_reg(12.0)).color(DIM));
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 3.0;
                            ui.horizontal_wrapped(|ui| {
                                let scores_str = format!(
                                    "{}: {}  |  {}: {}  |  GPU: {}  |  {}: {}  |  {}: {}",
                                    lbl_ov,
                                    fmt_u64_commas(item.overall.max(0) as u64),
                                    lbl_cpu,
                                    fmt_u64_commas(item.cpu.max(0) as u64),
                                    fmt_u64_commas(item.gpu.max(0) as u64),
                                    lbl_ram,
                                    fmt_u64_commas(item.ram.max(0) as u64),
                                    lbl_disk,
                                    fmt_u64_commas(item.disk.max(0) as u64),
                                );
                                ui.label(
                                    RichText::new(scores_str).font(font_bold(12.0)).color(TEXT),
                                );
                                if let Some((d_txt, d_col)) =
                                    calc_diff(item.overall as f64, st.avg_overall)
                                {
                                    draw_pill(ui, &format!("{} {}", d_txt, vs_avg), d_col);
                                }
                            });
                            if !item.hardware.is_empty() {
                                let hw_disp = if lang == Lang::RU {
                                    item.hardware.replace(" GB", " ГБ").replace(" MB", " МБ")
                                } else {
                                    item.hardware.clone()
                                };
                                ui.label(RichText::new(hw_disp).font(font_reg(11.0)).color(DIM));
                            }
                        });
                        ui.end_row();
                    }
                });
        });
    } else {
        card_frame().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.label(
                RichText::new(tr(lang, "bench_no_history"))
                    .font(font_reg(12.0))
                    .color(SUBTEXT),
            );
        });
    }
}
