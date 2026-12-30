use super::{PagesState, ProcSort, UiCtx};
use crate::config::{level_color, tr, CRIT, DIM, LINE, SUBTEXT, TEXT, WARN};
use crate::sensors::{hb_lang, TelemetrySnapshot};
use crate::widgets::{
    attach_dark_tooltip, card_frame, chip_button, font_bold, font_reg, section_header,
    styled_button, ButtonStyle,
};
use crate::win_sys;
use egui::{Align, Layout, RichText, Rounding, Sense, Ui, Vec2};
use std::time::{Duration, Instant};

pub fn draw_processes(
    ui: &mut Ui,
    snap: &TelemetrySnapshot,
    state: &mut PagesState,
    uictx: &mut UiCtx<'_>,
) {
    let lang = uictx.lang;
    let accent = uictx.accent;
    section_header(ui, tr(lang, "procs_title"), uictx.anim, 0);

    // Clear stale kill confirmation after 3.5s
    if let Some((_, until)) = state.confirm_kill {
        if Instant::now() > until {
            state.confirm_kill = None;
        } else {
            ui.ctx().request_repaint_after(Duration::from_millis(250));
        }
    }

    card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(
            RichText::new(tr(lang, "procs_subtitle"))
                .font(font_reg(11.5))
                .color(SUBTEXT),
        );
        ui.add_space(10.0);

        ui.horizontal(|ui| {
            let search_w = (ui.available_width() - 295.0).max(160.0);
            ui.add_sized(
                [search_w, 30.0],
                egui::TextEdit::singleline(&mut state.proc_search)
                    .hint_text(tr(lang, "procs_search_hint"))
                    .font(font_reg(12.0))
                    .margin(egui::Margin::symmetric(10.0, 6.0)),
            );

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if chip_button(
                    ui,
                    tr(lang, "procs_sort_name"),
                    state.proc_sort == ProcSort::Name,
                    accent,
                )
                .clicked()
                {
                    state.proc_sort = ProcSort::Name;
                }
                if chip_button(
                    ui,
                    tr(lang, "procs_sort_ram"),
                    state.proc_sort == ProcSort::Ram,
                    accent,
                )
                .clicked()
                {
                    state.proc_sort = ProcSort::Ram;
                }
                if chip_button(
                    ui,
                    tr(lang, "procs_sort_cpu"),
                    state.proc_sort == ProcSort::Cpu,
                    accent,
                )
                .clicked()
                {
                    state.proc_sort = ProcSort::Cpu;
                }
            });
        });
    });

    ui.add_space(10.0);

    let q = state.proc_search.trim().to_lowercase();
    let mut list: Vec<_> = snap
        .top_processes
        .iter()
        .filter(|p| {
            if q.is_empty() {
                true
            } else {
                p.name.to_lowercase().contains(&q) || p.pid.to_string().contains(&q)
            }
        })
        .cloned()
        .collect();

    match state.proc_sort {
        ProcSort::Cpu => list.sort_by(|a, b| {
            b.cpu_pct
                .partial_cmp(&a.cpu_pct)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then_with(|| b.mem_bytes.cmp(&a.mem_bytes))
        }),
        ProcSort::Ram => list.sort_by_key(|a| std::cmp::Reverse(a.mem_bytes)),
        ProcSort::Name => list.sort_by_key(|a| a.name.to_lowercase()),
    }
    list.truncate(40);

    card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        if list.is_empty() {
            ui.label(
                RichText::new(tr(lang, "procs_empty"))
                    .font(font_reg(12.0))
                    .color(DIM),
            );
            return;
        }

        let mem_total = snap.mem_total.max(1) as f32;
        egui::Grid::new("procs_list_grid")
            .num_columns(5)
            .spacing([14.0, 8.0])
            .striped(false)
            .show(ui, |ui| {
                ui.label(
                    RichText::new(tr(lang, "procs_col_app"))
                        .font(font_bold(11.0))
                        .color(DIM),
                );
                ui.label(
                    RichText::new(tr(lang, "procs_col_pid"))
                        .font(font_bold(11.0))
                        .color(DIM),
                );
                ui.label(
                    RichText::new(tr(lang, "procs_col_cpu"))
                        .font(font_bold(11.0))
                        .color(DIM),
                );
                ui.label(
                    RichText::new(tr(lang, "procs_col_ram"))
                        .font(font_bold(11.0))
                        .color(DIM),
                );
                ui.label(
                    RichText::new(tr(lang, "procs_col_actions"))
                        .font(font_bold(11.0))
                        .color(DIM),
                );
                ui.end_row();

                for proc_item in &list {
                    let clean_name = proc_item
                        .name
                        .strip_suffix(".exe")
                        .or_else(|| proc_item.name.strip_suffix(".EXE"))
                        .unwrap_or(&proc_item.name);

                    let name_resp = ui.add_sized(
                        [210.0, 22.0],
                        egui::Label::new(
                            RichText::new(clean_name).font(font_bold(12.0)).color(TEXT),
                        )
                        .truncate(),
                    );
                    if !proc_item.exe_path.is_empty() {
                        attach_dark_tooltip(name_resp, &proc_item.exe_path);
                    }

                    ui.label(
                        RichText::new(proc_item.pid.to_string())
                            .font(font_reg(11.5))
                            .color(DIM),
                    );

                    let cpu_col = if proc_item.cpu_pct >= 25.0 {
                        CRIT
                    } else if proc_item.cpu_pct >= 8.0 {
                        WARN
                    } else {
                        TEXT
                    };
                    ui.label(
                        RichText::new(format!("{:.1}%", proc_item.cpu_pct))
                            .font(font_bold(12.0))
                            .color(cpu_col),
                    );

                    ui.horizontal(|ui| {
                        let frac = (proc_item.mem_bytes as f32 / mem_total).clamp(0.0, 1.0);
                        let (r, _) = ui.allocate_exact_size(Vec2::new(42.0, 6.0), Sense::hover());
                        ui.painter().rect_filled(r, Rounding::same(3.0), LINE);
                        let fw = (r.width() * (frac * 3.0).min(1.0)).max(2.0);
                        ui.painter().rect_filled(
                            egui::Rect::from_min_size(r.min, Vec2::new(fw, r.height())),
                            Rounding::same(3.0),
                            level_color(frac * 100.0),
                        );
                        ui.label(
                            RichText::new(hb_lang(proc_item.mem_bytes as f64, lang))
                                .font(font_bold(11.5))
                                .color(SUBTEXT),
                        );
                    });

                    ui.horizontal(|ui| {
                        if !proc_item.exe_path.is_empty()
                            && styled_button(
                                ui,
                                tr(lang, "procs_btn_folder"),
                                ButtonStyle::secondary(24.0).width(62.0).text(SUBTEXT),
                            )
                            .clicked()
                        {
                            win_sys::reveal_file_in_explorer(&proc_item.exe_path);
                        }

                        let confirming = state
                            .confirm_kill
                            .map(|(pid, _)| pid == proc_item.pid)
                            .unwrap_or(false);
                        let (lbl, btn_style) = if confirming {
                            (
                                tr(lang, "procs_btn_confirm"),
                                ButtonStyle::secondary(24.0)
                                    .width(68.0)
                                    .bg(CRIT)
                                    .hover(CRIT),
                            )
                        } else {
                            (
                                tr(lang, "procs_btn_end"),
                                ButtonStyle::secondary(24.0)
                                    .width(68.0)
                                    .hover(CRIT)
                                    .text(SUBTEXT),
                            )
                        };
                        if styled_button(ui, lbl, btn_style).clicked() {
                            if confirming {
                                let _ = win_sys::terminate_process_by_pid(proc_item.pid);
                                state.confirm_kill = None;
                            } else {
                                state.confirm_kill =
                                    Some((proc_item.pid, Instant::now() + Duration::from_secs(4)));
                            }
                        }
                    });
                    ui.end_row();
                }
            });
    });
}
