use crate::config::{
    blend_color, level_color, tr, with_alpha, Lang, PulseMode, BG, BORDER, CARD, CARD_HOVER, CRIT,
    DIM, GREEN, HIST, LINE, OK, SIDE, SUBTEXT, TEXT, TOOLTIP_BG, WARN,
};
use crate::pages::PageId;
use egui::{
    epaint::{Mesh, Vertex},
    Align, Color32, FontFamily, FontId, Frame, Layout, Pos2, Rect, Rounding, Sense, Shape, Stroke,
    Ui, Vec2,
};
use std::collections::{HashMap, VecDeque};
use std::time::Instant;

pub fn font_reg(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn font_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("Bold".into()))
}

pub fn ease_out_cubic(t: f32) -> f32 {
    let c = t.clamp(0.0, 1.0);
    1.0 - (1.0 - c).powi(3)
}

pub struct UiAnimState {
    pub page_entered_at: Instant,
    pub lang_switched_at: Instant,
    pub enable_animations: bool,
    accent_from: Color32,
    accent_to: Color32,
    accent_changed_at: Instant,
    bar_values: HashMap<String, f32>,
    pub any_animating: bool,
}

impl Default for UiAnimState {
    fn default() -> Self {
        let now = Instant::now();
        let def_acc = crate::config::Theme::Indigo.accent();
        Self {
            page_entered_at: now,
            lang_switched_at: now - std::time::Duration::from_secs(5),
            enable_animations: true,
            accent_from: def_acc,
            accent_to: def_acc,
            accent_changed_at: now - std::time::Duration::from_secs(5),
            bar_values: HashMap::new(),
            any_animating: true,
        }
    }
}

impl UiAnimState {
    pub fn init_accent(&mut self, col: Color32) {
        self.accent_from = col;
        self.accent_to = col;
    }

    pub fn on_theme_change(&mut self, new_col: Color32) {
        if !self.enable_animations {
            self.accent_from = new_col;
            self.accent_to = new_col;
            return;
        }
        self.accent_from = self.current_accent();
        self.accent_to = new_col;
        self.accent_changed_at = Instant::now();
        self.any_animating = true;
    }

    pub fn current_accent(&mut self) -> Color32 {
        if !self.enable_animations {
            return self.accent_to;
        }
        let t = self.accent_changed_at.elapsed().as_secs_f32() / 0.28;
        if t < 1.0 {
            self.any_animating = true;
            blend_color(self.accent_from, self.accent_to, ease_out_cubic(t))
        } else {
            self.accent_to
        }
    }

    pub fn on_page_change(&mut self) {
        self.page_entered_at = Instant::now();
        if self.enable_animations {
            self.bar_values.clear();
            self.any_animating = true;
        }
    }

    pub fn on_lang_change(&mut self) {
        self.lang_switched_at = Instant::now();
        if self.enable_animations {
            self.any_animating = true;
        }
    }

    pub fn page_fade(&mut self, delay_ms: f32, duration_ms: f32) -> f32 {
        if !self.enable_animations {
            return 1.0;
        }
        let ms = self.page_entered_at.elapsed().as_secs_f32() * 1000.0;
        let t = (ms - delay_ms) / duration_ms.max(16.0);
        if t < 1.0 {
            self.any_animating = true;
        }
        ease_out_cubic(t)
    }

    pub fn lang_fade(&mut self, delay_ms: f32, duration_ms: f32) -> f32 {
        if !self.enable_animations {
            return 1.0;
        }
        let ms = self.lang_switched_at.elapsed().as_secs_f32() * 1000.0;
        let t = (ms - delay_ms) / duration_ms.max(16.0);
        if t < 1.0 {
            self.any_animating = true;
        }
        ease_out_cubic(t)
    }

    pub fn combined_fade(&mut self, delay_ms: f32, duration_ms: f32) -> f32 {
        let p = self.page_fade(delay_ms, duration_ms);
        let l = self.lang_fade(delay_ms * 0.5, duration_ms);
        p.min(l)
    }

    pub fn graph_reveal(&mut self, delay_ms: f32) -> f32 {
        if !self.enable_animations {
            return 1.0;
        }
        let ms = self.page_entered_at.elapsed().as_secs_f32() * 1000.0;
        let t = (ms - delay_ms) / 240.0;
        if t < 1.0 {
            self.any_animating = true;
        }
        ease_out_cubic(t)
    }

    pub fn smooth_bar(&mut self, id: &str, target_pct: f32, dt: f32, delay_ms: f32) -> f32 {
        let target = target_pct.clamp(0.0, 100.0);
        if !self.enable_animations {
            self.bar_values.insert(id.to_string(), target);
            return target;
        }
        let ms = self.page_entered_at.elapsed().as_secs_f32() * 1000.0;
        let cur = self.bar_values.entry(id.to_string()).or_insert(0.0);
        if ms < delay_ms {
            self.any_animating = true;
            return *cur;
        }
        let diff = target - *cur;
        if diff.abs() < 0.08 {
            *cur = target;
        } else {
            let factor = 1.0 - (-17.0 * dt.clamp(0.001, 0.1)).exp();
            *cur += diff * factor;
            self.any_animating = true;
        }
        *cur
    }
}

pub fn draw_nav_icon(painter: &egui::Painter, center: Pos2, page: PageId, color: Color32) {
    let s = Stroke::new(1.5_f32, color);
    let thin = Stroke::new(1.3_f32, color);
    let cx = center.x;
    let cy = center.y;

    match page {
        PageId::Overview => {
            let roof = vec![
                Pos2::new(cx - 6.0, cy - 0.5),
                Pos2::new(cx, cy - 6.0),
                Pos2::new(cx + 6.0, cy - 0.5),
            ];
            painter.add(Shape::line(roof, s));
            let body = vec![
                Pos2::new(cx - 4.5, cy - 0.5),
                Pos2::new(cx - 4.5, cy + 5.5),
                Pos2::new(cx + 4.5, cy + 5.5),
                Pos2::new(cx + 4.5, cy - 0.5),
            ];
            painter.add(Shape::line(body, thin));
        }
        PageId::Cpu => {
            let chip = Rect::from_center_size(center, Vec2::splat(8.0));
            painter.rect_stroke(chip, Rounding::same(2.0), s);
            painter.rect_filled(
                Rect::from_center_size(center, Vec2::splat(3.0)),
                Rounding::same(0.8),
                color,
            );
            for d in [-2.2_f32, 2.2_f32] {
                painter.line_segment(
                    [Pos2::new(cx + d, cy - 4.2), Pos2::new(cx + d, cy - 6.5)],
                    thin,
                );
                painter.line_segment(
                    [Pos2::new(cx + d, cy + 4.2), Pos2::new(cx + d, cy + 6.5)],
                    thin,
                );
                painter.line_segment(
                    [Pos2::new(cx - 4.2, cy + d), Pos2::new(cx - 6.5, cy + d)],
                    thin,
                );
                painter.line_segment(
                    [Pos2::new(cx + 4.2, cy + d), Pos2::new(cx + 6.5, cy + d)],
                    thin,
                );
            }
        }
        PageId::Memory => {
            let stick = Rect::from_center_size(Pos2::new(cx, cy - 0.5), Vec2::new(12.0, 6.5));
            painter.rect_stroke(stick, Rounding::same(1.5), s);
            for dx in [-3.5_f32, 0.0, 3.5] {
                painter.line_segment(
                    [Pos2::new(cx + dx, cy + 3.0), Pos2::new(cx + dx, cy + 5.5)],
                    thin,
                );
                painter.rect_filled(
                    Rect::from_center_size(Pos2::new(cx + dx, cy - 0.5), Vec2::splat(2.0)),
                    Rounding::same(0.5),
                    color,
                );
            }
        }
        PageId::Disks => {
            let drive = Rect::from_center_size(center, Vec2::new(12.0, 9.0));
            painter.rect_stroke(drive, Rounding::same(2.2), s);
            painter.line_segment(
                [Pos2::new(cx - 5.5, cy + 1.5), Pos2::new(cx + 5.5, cy + 1.5)],
                thin,
            );
            painter.circle_filled(Pos2::new(cx + 3.2, cy + 3.0), 1.1, color);
        }
        PageId::Network => {
            painter.line_segment(
                [Pos2::new(cx - 2.8, cy - 5.0), Pos2::new(cx - 2.8, cy + 4.5)],
                s,
            );
            painter.line_segment(
                [Pos2::new(cx - 5.2, cy + 2.0), Pos2::new(cx - 2.8, cy + 4.8)],
                thin,
            );
            painter.line_segment(
                [Pos2::new(cx - 0.4, cy + 2.0), Pos2::new(cx - 2.8, cy + 4.8)],
                thin,
            );
            painter.line_segment(
                [Pos2::new(cx + 2.8, cy + 5.0), Pos2::new(cx + 2.8, cy - 4.5)],
                s,
            );
            painter.line_segment(
                [Pos2::new(cx + 0.4, cy - 2.0), Pos2::new(cx + 2.8, cy - 4.8)],
                thin,
            );
            painter.line_segment(
                [Pos2::new(cx + 5.2, cy - 2.0), Pos2::new(cx + 2.8, cy - 4.8)],
                thin,
            );
        }
        PageId::Processes => {
            for (dy, len) in [(-4.0_f32, 10.5_f32), (0.0, 7.5), (4.0, 9.5)] {
                painter.circle_filled(Pos2::new(cx - 5.2, cy + dy), 1.2, color);
                painter.line_segment(
                    [
                        Pos2::new(cx - 2.2, cy + dy),
                        Pos2::new(cx - 2.2 + len - 2.5, cy + dy),
                    ],
                    s,
                );
            }
        }
        PageId::Gaming => {
            let body = Rect::from_center_size(center, Vec2::new(13.0, 8.2));
            painter.rect_stroke(body, Rounding::same(4.0), s);
            painter.line_segment([Pos2::new(cx - 4.4, cy), Pos2::new(cx - 1.6, cy)], thin);
            painter.line_segment(
                [Pos2::new(cx - 3.0, cy - 1.4), Pos2::new(cx - 3.0, cy + 1.4)],
                thin,
            );
            painter.circle_filled(Pos2::new(cx + 2.2, cy + 1.1), 1.0, color);
            painter.circle_filled(Pos2::new(cx + 4.1, cy - 1.0), 1.0, color);
        }
        PageId::Sensors => {
            painter.circle_filled(Pos2::new(cx, cy + 3.8), 2.6, color);
            let stem = Rect::from_center_size(Pos2::new(cx, cy - 1.5), Vec2::new(3.6, 8.5));
            painter.rect_stroke(stem, Rounding::same(1.8), thin);
            painter.line_segment([Pos2::new(cx, cy - 1.5), Pos2::new(cx, cy + 2.5)], s);
        }
        PageId::Benchmark => {
            let r = 5.8_f32;
            let mut arc = Vec::with_capacity(13);
            for i in 0..=12 {
                let ang = std::f32::consts::PI * (0.85 + 1.3 * (i as f32 / 12.0));
                arc.push(Pos2::new(cx + r * ang.cos(), cy + 1.0 + r * ang.sin()));
            }
            painter.add(Shape::line(arc, s));
            painter.line_segment([Pos2::new(cx, cy + 1.5), Pos2::new(cx + 3.4, cy - 2.4)], s);
            painter.circle_filled(Pos2::new(cx, cy + 1.5), 1.5, color);
        }
        PageId::System => {
            let mon = Rect::from_center_size(Pos2::new(cx, cy - 1.5), Vec2::new(12.0, 8.2));
            painter.rect_stroke(mon, Rounding::same(2.0), s);
            painter.line_segment([Pos2::new(cx, cy + 2.8), Pos2::new(cx, cy + 5.2)], thin);
            painter.line_segment(
                [Pos2::new(cx - 3.5, cy + 5.3), Pos2::new(cx + 3.5, cy + 5.3)],
                s,
            );
        }
        PageId::Settings => {
            painter.circle_stroke(center, 4.2, s);
            painter.circle_stroke(center, 1.7, thin);
            for i in 0..6 {
                let a = (i as f32) * (std::f32::consts::TAU / 6.0);
                let p1 = Pos2::new(cx + 4.4 * a.cos(), cy + 4.4 * a.sin());
                let p2 = Pos2::new(cx + 6.3 * a.cos(), cy + 6.3 * a.sin());
                painter.line_segment([p1, p2], s);
            }
        }
    }
}

pub struct HeartbeatMonitor {
    mode: PulseMode,
    phase: f32,
    wave_time: f32,
    cpu_load: f32,
    cpu_smooth: f32,
    in_game: bool,
    samples: VecDeque<f32>,
    per_cpu: Vec<f32>,
    eq_bars: Vec<f32>,
    eq_peaks: Vec<f32>,
    last_frame: Instant,
    last_step: Instant,
}

impl Default for HeartbeatMonitor {
    fn default() -> Self {
        let now = Instant::now();
        Self {
            mode: PulseMode::Ecg,
            phase: 0.0,
            wave_time: 0.0,
            cpu_load: 10.0,
            cpu_smooth: 10.0,
            in_game: false,
            samples: VecDeque::from(vec![0.0; 72]),
            per_cpu: Vec::new(),
            eq_bars: vec![0.0; 16],
            eq_peaks: vec![0.0; 16],
            last_frame: now,
            last_step: now,
        }
    }
}

impl HeartbeatMonitor {
    pub fn with_mode(mode: PulseMode) -> Self {
        Self {
            mode,
            ..Self::default()
        }
    }

    pub fn set_telemetry(&mut self, cpu_pct: Option<f64>, per_cpu: &[f64], in_game: bool) {
        if let Some(v) = cpu_pct {
            self.cpu_load = (v as f32).clamp(0.0, 100.0);
        }
        self.in_game = in_game;
        if !per_cpu.is_empty() {
            self.per_cpu.clear();
            self.per_cpu
                .extend(per_cpu.iter().map(|&v| (v as f32).clamp(0.0, 100.0)));
        }
    }

    fn ecg_wave(t: f32) -> f32 {
        let pi = std::f32::consts::PI;
        if (0.10..0.19).contains(&t) {
            return 0.17 * ((t - 0.10) / 0.09 * pi).sin();
        }
        if (0.25..0.29).contains(&t) {
            return -0.22 * ((t - 0.25) / 0.04 * pi).sin();
        }
        if (0.29..0.35).contains(&t) {
            return 1.0 * ((t - 0.29) / 0.06 * pi).sin();
        }
        if (0.35..0.40).contains(&t) {
            return -0.36 * ((t - 0.35) / 0.05 * pi).sin();
        }
        if (0.52..0.68).contains(&t) {
            return 0.26 * ((t - 0.52) / 0.16 * pi).sin();
        }
        0.0
    }

    /// Paints the clean textless CPU-reactive pulse visualizer and returns `Some(new_mode)`
    /// if the user clicked to switch visual style.
    pub fn update_and_paint(
        &mut self,
        ui: &mut Ui,
        accent: Color32,
        lang: Lang,
    ) -> Option<PulseMode> {
        let now = Instant::now();
        let dt = now.duration_since(self.last_frame).as_secs_f32().min(0.1);
        self.last_frame = now;

        self.cpu_smooth += (self.cpu_load - self.cpu_smooth) * (dt * 5.0).min(1.0);
        let load_n = (self.cpu_smooth / 100.0).clamp(0.0, 1.0);

        let elapsed_ms = now.duration_since(self.last_step).as_secs_f32() * 1000.0;
        if elapsed_ms >= 20.0 {
            let steps = ((elapsed_ms / 22.0) as usize).clamp(1, 5);
            self.last_step = now;
            self.wave_time += elapsed_ms * 0.001;

            // Strongly CPU-dependent cadence & amplitude:
            // Idle (5%): slow relaxed ~0.65 beats/s, gentle 38% amplitude
            // Medium (50%): energetic ~1.7 beats/s, 72% amplitude
            // Heavy (95%): rapid ~3.3 beats/s, full 100% sharp peaks
            let beats_per_sec = 0.55 + load_n * 2.85;
            let phase_step = beats_per_sec * 0.022;
            let amp = 0.34 + load_n.sqrt() * 0.66;
            let jitter_amp = 0.008 + load_n * 0.045;

            for _ in 0..steps {
                self.phase = (self.phase + phase_step) % 1.0;
                let micro = ((self.wave_time * 41.0).sin() * 0.65
                    + (self.wave_time * 89.0).cos() * 0.35)
                    * jitter_amp;
                let val = (Self::ecg_wave(self.phase) * amp + micro).clamp(-0.55, 1.05);
                if self.samples.len() >= 72 {
                    self.samples.pop_front();
                }
                self.samples.push_back(val);
            }

            let n_bars = 16usize;
            for i in 0..n_bars {
                let target = if !self.per_cpu.is_empty() {
                    let src_idx = (i * self.per_cpu.len()) / n_bars;
                    (self.per_cpu[src_idx] / 100.0).clamp(0.05, 1.0)
                } else {
                    (load_n * (0.45 + 0.55 * (self.wave_time * 3.0 + i as f32).sin().abs()))
                        .clamp(0.05, 1.0)
                };
                self.eq_bars[i] += (target - self.eq_bars[i]) * 0.32;
                if self.eq_bars[i] > self.eq_peaks[i] {
                    self.eq_peaks[i] = self.eq_bars[i];
                } else {
                    self.eq_peaks[i] = (self.eq_peaks[i] - 0.015).max(self.eq_bars[i]);
                }
            }
        }

        let desired = Vec2::new(ui.available_width().max(170.0), 38.0);
        let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());

        let mut mode_changed = None;
        if resp.clicked() || resp.secondary_clicked() {
            self.mode = self.mode.next();
            mode_changed = Some(self.mode);
        }

        let active_col = if self.cpu_smooth >= 85.0 {
            CRIT
        } else if self.cpu_smooth >= 60.0 {
            WARN
        } else if self.in_game {
            GREEN
        } else {
            accent
        };

        let painter = ui.painter_at(rect);
        let bg = blend_color(BG, SIDE, 0.35);
        let border_col = if resp.hovered() {
            blend_color(BORDER, active_col, 0.45)
        } else {
            BORDER
        };
        painter.rect(
            rect,
            Rounding::same(10.0),
            bg,
            Stroke::new(1.0_f32, border_col),
        );

        let plot_top = rect.top() + 5.0;
        let plot_bot = rect.bottom() - 5.0;
        let plot_left = rect.left() + 6.0;
        let plot_right = rect.right() - 6.0;

        let grid_col = with_alpha(LINE, 70);
        for gx in 1..6 {
            let x = plot_left + (plot_right - plot_left) * (gx as f32 / 6.0);
            painter.line_segment(
                [Pos2::new(x, plot_top), Pos2::new(x, plot_bot)],
                Stroke::new(1.0_f32, grid_col),
            );
        }

        match self.mode {
            PulseMode::Ecg => {
                let mid_y = plot_top + (plot_bot - plot_top) * 0.68;
                let scale_y = (plot_bot - plot_top) * 0.66;

                draw_dashed_line(
                    &painter,
                    Pos2::new(plot_left, mid_y),
                    Pos2::new(plot_right, mid_y),
                    2.0,
                    3.0,
                    Stroke::new(1.0_f32, with_alpha(LINE, 115)),
                );

                let n = self.samples.len();
                if n >= 2 {
                    let step_x = (plot_right - plot_left - 2.0) / (n - 1) as f32;
                    let mut pts = Vec::with_capacity(n);
                    for (i, &sample) in self.samples.iter().enumerate() {
                        let x = plot_left + i as f32 * step_x;
                        let y = (mid_y - sample * scale_y).clamp(plot_top, plot_bot);
                        pts.push(Pos2::new(x, y));
                    }

                    let top_fill = with_alpha(active_col, 44);
                    let bot_fill = with_alpha(active_col, 0);
                    let mut mesh = Mesh::default();
                    for &p in &pts {
                        mesh.vertices.push(Vertex {
                            pos: p,
                            uv: Pos2::ZERO,
                            color: top_fill,
                        });
                        mesh.vertices.push(Vertex {
                            pos: Pos2::new(p.x, plot_bot),
                            uv: Pos2::ZERO,
                            color: bot_fill,
                        });
                    }
                    for i in 0..(pts.len() - 1) {
                        let b = (i * 2) as u32;
                        mesh.indices
                            .extend_from_slice(&[b, b + 1, b + 2, b + 1, b + 3, b + 2]);
                    }
                    painter.add(Shape::mesh(mesh));

                    for i in 0..(n - 1) {
                        let a = ((i as f32 / n as f32).powf(1.25)).max(0.16);
                        let seg_c = blend_color(bg, active_col, a);
                        painter.line_segment([pts[i], pts[i + 1]], Stroke::new(1.8_f32, seg_c));
                    }

                    if let Some(&tip) = pts.last() {
                        painter.circle(tip, 2.3, Color32::WHITE, Stroke::new(1.3_f32, active_col));
                    }
                }
            }
            PulseMode::Spectrum => {
                let n = self.eq_bars.len();
                let gap = 2.5_f32;
                let bw = ((plot_right - plot_left) - gap * (n - 1) as f32) / n as f32;
                let max_h = (plot_bot - plot_top).max(6.0);

                for i in 0..n {
                    let x0 = plot_left + i as f32 * (bw + gap);
                    let v = self.eq_bars[i].clamp(0.05, 1.0);
                    let pk = self.eq_peaks[i].clamp(v, 1.0);
                    let bh = (v * max_h).max(2.0);
                    let bar_col = if v >= 0.85 {
                        CRIT
                    } else if v >= 0.60 {
                        WARN
                    } else {
                        blend_color(active_col, OK, (i as f32 / n as f32) * 0.35)
                    };
                    let r = Rect::from_min_max(
                        Pos2::new(x0, plot_bot - bh),
                        Pos2::new(x0 + bw, plot_bot),
                    );
                    painter.rect_filled(r, Rounding::same(2.0), bar_col);

                    let py = (plot_bot - pk * max_h).clamp(plot_top, plot_bot - 1.5);
                    painter.rect_filled(
                        Rect::from_min_size(Pos2::new(x0, py), Vec2::new(bw, 1.8)),
                        Rounding::same(1.0),
                        TEXT,
                    );
                }
            }
            PulseMode::Wave => {
                let mid_y = plot_top + (plot_bot - plot_top) * 0.50;
                let amp_max = (plot_bot - plot_top) * 0.46;
                let segs = 48usize;
                let freq = 2.0 + load_n * 3.8;
                let speed = 2.6 + load_n * 6.5;
                let amp = 0.28 + load_n.sqrt() * 0.72;

                let mut pts1 = Vec::with_capacity(segs + 1);
                let mut pts2 = Vec::with_capacity(segs + 1);
                for i in 0..=segs {
                    let u = i as f32 / segs as f32;
                    let env = (u * std::f32::consts::PI).sin().powf(0.65);
                    let x = plot_left + u * (plot_right - plot_left);
                    let y1 = mid_y
                        - (u * freq * std::f32::consts::TAU - self.wave_time * speed).sin()
                            * amp
                            * amp_max
                            * env;
                    let y2 = mid_y
                        - (u * (freq * 1.45) * std::f32::consts::TAU
                            + self.wave_time * (speed * 0.8))
                            .cos()
                            * (amp * 0.65)
                            * amp_max
                            * env;
                    pts1.push(Pos2::new(x, y1.clamp(plot_top, plot_bot)));
                    pts2.push(Pos2::new(x, y2.clamp(plot_top, plot_bot)));
                }
                let sec_col = blend_color(OK, active_col, 0.35);
                painter.add(Shape::line(
                    pts2,
                    Stroke::new(1.3_f32, with_alpha(sec_col, 150)),
                ));
                painter.add(Shape::line(pts1, Stroke::new(1.8_f32, active_col)));
            }
        }

        attach_dark_tooltip(resp, tr(lang, "pulse_tip"));

        mode_changed
    }
}

fn draw_dashed_line(
    painter: &egui::Painter,
    p0: Pos2,
    p1: Pos2,
    dash_len: f32,
    gap_len: f32,
    stroke: Stroke,
) {
    let delta = p1 - p0;
    let total = delta.length();
    if total < 1e-3 {
        return;
    }
    let dir = delta / total;
    let mut dist = 0.0;
    let stride = dash_len + gap_len;
    while dist < total {
        let end = (dist + dash_len).min(total);
        painter.line_segment([p0 + dir * dist, p0 + dir * end], stroke);
        dist += stride;
    }
}

fn smooth_catmull_rom(pts: &[Pos2], min_y: f32, max_y: f32) -> Vec<Pos2> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let subdiv = 4;
    let mut out = Vec::with_capacity((pts.len() - 1) * subdiv + 1);
    for i in 0..(pts.len() - 1) {
        let p0 = if i == 0 { pts[0] } else { pts[i - 1] };
        let p1 = pts[i];
        let p2 = pts[i + 1];
        let p3 = if i + 2 < pts.len() {
            pts[i + 2]
        } else {
            pts[pts.len() - 1]
        };

        out.push(p1);
        for s in 1..subdiv {
            let t = s as f32 / subdiv as f32;
            let t2 = t * t;
            let t3 = t2 * t;
            let x = 0.5
                * ((2.0 * p1.x)
                    + (-p0.x + p2.x) * t
                    + (2.0 * p0.x - 5.0 * p1.x + 4.0 * p2.x - p3.x) * t2
                    + (-p0.x + 3.0 * p1.x - 3.0 * p2.x + p3.x) * t3);
            let y = 0.5
                * ((2.0 * p1.y)
                    + (-p0.y + p2.y) * t
                    + (2.0 * p0.y - 5.0 * p1.y + 4.0 * p2.y - p3.y) * t2
                    + (-p0.y + 3.0 * p1.y - 3.0 * p2.y + p3.y) * t3);
            out.push(Pos2::new(x, y.clamp(min_y, max_y)));
        }
    }
    if let Some(&last) = pts.last() {
        out.push(last);
    }
    out
}

fn draw_gradient_area_fill(
    painter: &egui::Painter,
    pts: &[Pos2],
    bottom_y: f32,
    col: Color32,
    reveal: f32,
) {
    if pts.len() < 2 {
        return;
    }
    let top_col = with_alpha(col, (64.0 * reveal).round().clamp(0.0, 255.0) as u8);
    let bot_col = with_alpha(col, 0);

    let mut mesh = Mesh::default();
    let uv = egui::Pos2::ZERO;
    for &p in pts {
        mesh.vertices.push(Vertex {
            pos: p,
            uv,
            color: top_col,
        });
        mesh.vertices.push(Vertex {
            pos: Pos2::new(p.x, bottom_y),
            uv,
            color: bot_col,
        });
    }
    for i in 0..(pts.len() - 1) {
        let base = (i * 2) as u32;
        mesh.indices.extend_from_slice(&[base, base + 1, base + 2]);
        mesh.indices
            .extend_from_slice(&[base + 1, base + 3, base + 2]);
    }
    painter.add(Shape::mesh(mesh));
}

pub fn draw_graph(
    ui: &mut Ui,
    series: &[(&VecDeque<f64>, Color32)],
    fixed_max: Option<f64>,
    height: f32,
    reveal: f32,
    hover_formatter: Option<&dyn Fn(f64) -> String>,
) {
    let width = ui.available_width().max(40.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter_at(rect);

    painter.rect_filled(rect, Rounding::same(8.0), blend_color(CARD, BG, 0.25));

    for i in 1..=3 {
        let y = rect.top() + rect.height() * (i as f32 / 4.0);
        draw_dashed_line(
            &painter,
            Pos2::new(rect.left() + 4.0, y),
            Pos2::new(rect.right() - 4.0, y),
            2.5,
            3.5,
            Stroke::new(1.0_f32, with_alpha(LINE, 180)),
        );
    }

    if series.is_empty() || rect.width() < 20.0 {
        return;
    }

    let top_val = fixed_max.unwrap_or_else(|| {
        let max_v = series
            .iter()
            .flat_map(|(s, _)| s.iter().copied())
            .fold(0.0_f64, f64::max);
        (max_v * 1.15).max(1.0)
    });

    let step = (rect.width() - 6.0) / (HIST.saturating_sub(1).max(1) as f32);
    let pad_y = 7.0_f32;
    let usable_h = (rect.height() - pad_y * 2.0).max(4.0);
    let min_y = rect.top() + pad_y;
    let max_y = rect.bottom() - pad_y;

    for &(data, col) in series {
        let len = data.len();
        if len < 2 {
            continue;
        }
        let vis_count = ((len as f32 * reveal).round() as usize).clamp(2, len);
        let mut raw_pts = Vec::with_capacity(vis_count);
        for (i, &v) in data.iter().enumerate().take(vis_count) {
            let x = (rect.right() - 3.0) - (len - 1 - i) as f32 * step;
            let norm = (v / top_val).clamp(0.0, 1.0) as f32;
            let y = max_y - norm * usable_h;
            raw_pts.push(Pos2::new(x, y));
        }

        let smooth_pts = smooth_catmull_rom(&raw_pts, min_y, max_y);
        draw_gradient_area_fill(&painter, &smooth_pts, rect.bottom(), col, reveal);
        painter.add(Shape::line(smooth_pts.clone(), Stroke::new(2.0_f32, col)));

        if let Some(&tip) = smooth_pts.last() {
            let halo = with_alpha(col, 95);
            painter.circle_filled(tip, 5.2, halo);
            painter.circle(tip, 2.5, Color32::WHITE, Stroke::new(1.5_f32, col));
        }
    }

    if reveal >= 0.99 {
        if let Some(pos) = resp.hover_pos() {
            if rect.contains(pos) {
                let rel_x = (pos.x - (rect.left() + 3.0)).clamp(0.0, rect.width() - 6.0);
                let idx = ((rel_x / (rect.width() - 6.0).max(1.0)) * (HIST - 1) as f32)
                    .round()
                    .clamp(0.0, (HIST - 1) as f32) as usize;
                let cx = rect.left() + 3.0 + idx as f32 * step;

                draw_dashed_line(
                    &painter,
                    Pos2::new(cx, rect.top() + 2.0),
                    Pos2::new(cx, rect.bottom() - 2.0),
                    2.0,
                    2.5,
                    Stroke::new(1.0_f32, with_alpha(TEXT, 190)),
                );

                let parts: Vec<String> = series
                    .iter()
                    .filter_map(|(s, _)| {
                        s.get(idx).map(|&v| match hover_formatter {
                            Some(fmt_fn) => fmt_fn(v),
                            None => format!("{:.2}", v),
                        })
                    })
                    .collect();

                if !parts.is_empty() {
                    let txt = parts.join("  ·  ");
                    let galley = painter.layout_no_wrap(txt, font_bold(10.5), TEXT);
                    let pill_w = galley.size().x + 12.0;
                    let pill_h = galley.size().y + 6.0;
                    let tx = if cx + 8.0 + pill_w > rect.right() {
                        (cx - 8.0 - pill_w).max(rect.left() + 4.0)
                    } else {
                        cx + 8.0
                    };
                    let pill = Rect::from_min_size(
                        Pos2::new(tx, rect.top() + 5.0),
                        Vec2::new(pill_w, pill_h),
                    );
                    painter.rect(
                        pill,
                        Rounding::same(6.0),
                        TOOLTIP_BG,
                        Stroke::new(1.0_f32, BORDER),
                    );
                    painter.galley(Pos2::new(pill.left() + 6.0, pill.top() + 3.0), galley, TEXT);
                }
            }
        }
    }
}

pub fn card_frame() -> Frame {
    Frame::none()
        .fill(CARD)
        .rounding(Rounding::same(14.0))
        .stroke(Stroke::new(1.0_f32, BORDER))
        .inner_margin(egui::Margin::symmetric(18.0, 14.0))
}

pub fn hero_banner_frame(tint: Color32) -> Frame {
    Frame::none()
        .fill(blend_color(CARD, tint, 0.09))
        .rounding(Rounding::same(14.0))
        .stroke(Stroke::new(1.0_f32, blend_color(BORDER, tint, 0.35)))
        .inner_margin(egui::Margin::symmetric(18.0, 14.0))
}

pub fn draw_pill(ui: &mut Ui, text: &str, col: Color32) {
    let bg = blend_color(CARD, col, 0.16);
    let border = blend_color(CARD, col, 0.38);
    Frame::none()
        .fill(bg)
        .rounding(Rounding::same(99.0))
        .stroke(Stroke::new(1.0_f32, border))
        .inner_margin(egui::Margin::symmetric(9.0, 2.5))
        .show(ui, |ui| {
            ui.label(egui::RichText::new(text).font(font_bold(10.5)).color(col));
        });
}

pub fn section_header(ui: &mut Ui, text: &str, anim: &mut UiAnimState, idx: usize) {
    let alpha = anim.combined_fade(idx as f32 * 40.0, 150.0);
    let col = blend_color(BG, DIM, alpha);
    ui.add_space(6.0);
    ui.label(
        egui::RichText::new(text.to_uppercase())
            .font(font_bold(10.5))
            .color(col),
    );
    ui.add_space(5.0);
}

pub struct GraphPanel<'a> {
    pub title: &'a str,
    pub badge: Option<(&'a str, Color32)>,
    pub value: &'a str,
    pub sub: &'a str,
    pub series: &'a [(&'a VecDeque<f64>, Color32)],
    pub fixed_max: Option<f64>,
    pub delay_ms: f32,
    pub hover_fmt: Option<&'a dyn Fn(f64) -> String>,
}

pub fn draw_panel(ui: &mut Ui, spec: &GraphPanel<'_>, anim: &mut UiAnimState) {
    let t_fade = anim.combined_fade(spec.delay_ms, 180.0);
    let v_fade = anim.page_fade(spec.delay_ms + 30.0, 180.0);
    let s_fade = anim.page_fade(spec.delay_ms + 60.0, 180.0);
    let reveal = anim.graph_reveal(spec.delay_ms);

    card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.horizontal(|ui| {
            ui.label(
                egui::RichText::new(spec.title)
                    .font(font_bold(11.5))
                    .color(blend_color(CARD, DIM, t_fade)),
            );
            if let Some((b_txt, b_col)) = spec.badge {
                ui.add_space(6.0);
                draw_pill(ui, b_txt, b_col);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(spec.value)
                        .font(font_bold(19.0))
                        .color(blend_color(CARD, TEXT, v_fade)),
                );
            });
        });

        ui.add_space(8.0);
        draw_graph(
            ui,
            spec.series,
            spec.fixed_max,
            92.0,
            reveal,
            spec.hover_fmt,
        );
        ui.add_space(8.0);

        ui.label(
            egui::RichText::new(if spec.sub.is_empty() { " " } else { spec.sub })
                .font(font_reg(11.5))
                .color(blend_color(CARD, SUBTEXT, s_fade)),
        );
    });
}

pub struct TableRow<'a> {
    pub key: &'a str,
    pub value: String,
    pub tip_key: Option<&'a str>,
    pub value_color: Option<Color32>,
}

impl<'a> TableRow<'a> {
    pub fn plain(key: &'a str, value: String, tip_key: Option<&'a str>) -> Self {
        Self {
            key,
            value,
            tip_key,
            value_color: None,
        }
    }

    pub fn colored(key: &'a str, value: String, tip_key: Option<&'a str>, col: Color32) -> Self {
        Self {
            key,
            value,
            tip_key,
            value_color: Some(col),
        }
    }
}

pub fn draw_table(
    ui: &mut Ui,
    id_salt: &str,
    rows: &[TableRow<'_>],
    lang: Lang,
    accent: Color32,
    anim: &mut UiAnimState,
    base_delay_ms: f32,
) {
    card_frame().show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        egui::Grid::new(id_salt)
            .num_columns(2)
            .spacing([20.0, 9.0])
            .min_col_width(155.0)
            .show(ui, |ui| {
                for (idx, row) in rows.iter().enumerate() {
                    let delay = base_delay_ms + idx as f32 * 25.0;
                    let fade = anim.combined_fade(delay, 160.0);
                    let key_col = blend_color(CARD, DIM, fade);
                    let target_val = row.value_color.unwrap_or(TEXT);
                    let val_col = blend_color(CARD, target_val, fade);
                    let icon_col = blend_color(CARD, accent, fade);

                    let cell_resp = ui
                        .horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            let r1 = ui.label(
                                egui::RichText::new(row.key)
                                    .font(font_reg(12.5))
                                    .color(key_col),
                            );
                            if row.tip_key.is_some() {
                                let r2 = ui.label(
                                    egui::RichText::new(" ⓘ")
                                        .font(font_reg(11.0))
                                        .color(icon_col),
                                );
                                r1.union(r2)
                            } else {
                                r1
                            }
                        })
                        .inner;

                    if let Some(tip_k) = row.tip_key {
                        let tip_txt = tr(lang, tip_k);
                        if !tip_txt.is_empty() {
                            attach_dark_tooltip(cell_resp, tip_txt);
                        }
                    }

                    ui.label(
                        egui::RichText::new(&row.value)
                            .font(font_bold(12.5))
                            .color(val_col),
                    );
                    ui.end_row();
                }
            });
    });
}

pub fn attach_dark_tooltip(resp: egui::Response, text: &str) {
    resp.on_hover_ui(|ui| {
        ui.set_max_width(340.0);
        ui.label(egui::RichText::new(text).font(font_reg(11.5)).color(TEXT));
    });
}

pub struct BarRow<'a> {
    pub id: &'a str,
    pub label: &'a str,
    pub label_w: f32,
    pub pct: f64,
    pub sub: Option<&'a str>,
    pub delay_ms: f32,
}

pub fn draw_bar_row(ui: &mut Ui, row: &BarRow<'_>, anim: &mut UiAnimState) {
    let dt = ui.input(|i| i.stable_dt);
    let cur_pct = anim.smooth_bar(row.id, row.pct as f32, dt, row.delay_ms);
    let fade = anim.combined_fade(row.delay_ms, 160.0);
    let col = level_color(cur_pct);
    let val_text = format!("{:.1}%", row.pct.clamp(0.0, 100.0));

    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        ui.horizontal(|ui| {
            ui.add_sized(
                [row.label_w, 19.0],
                egui::Label::new(
                    egui::RichText::new(row.label)
                        .font(font_bold(11.5))
                        .color(blend_color(CARD, SUBTEXT, fade)),
                ),
            );

            let val_w = 64.0;
            let bar_w = (ui.available_width() - val_w - 12.0).max(40.0);
            let (bar_rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, 19.0), Sense::hover());
            let track = Rect::from_center_size(bar_rect.center(), Vec2::new(bar_w, 9.0));
            ui.painter().rect_filled(track, Rounding::same(4.5), LINE);
            let fill_w = (track.width() * (cur_pct / 100.0).clamp(0.0, 1.0)).max(0.0);
            if fill_w > 0.5 {
                let fill_rect = Rect::from_min_size(track.min, Vec2::new(fill_w, track.height()));
                ui.painter()
                    .rect_filled(fill_rect, Rounding::same(4.5), col);
            }

            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_sized(
                    [val_w, 19.0],
                    egui::Label::new(
                        egui::RichText::new(val_text)
                            .font(font_bold(11.5))
                            .color(blend_color(CARD, TEXT, fade)),
                    ),
                );
            });
        });

        if let Some(sub_txt) = row.sub {
            ui.horizontal(|ui| {
                ui.add_space(row.label_w + 8.0);
                ui.label(
                    egui::RichText::new(sub_txt)
                        .font(font_reg(10.5))
                        .color(blend_color(CARD, DIM, fade)),
                );
            });
        }
    });
}

pub fn toggle_switch(
    ui: &mut Ui,
    on: &mut bool,
    accent: Color32,
    label: &str,
    text_col: Color32,
) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let desired = Vec2::new(36.0, 20.0);
        let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
        if resp.clicked() {
            *on = !*on;
            changed = true;
        }
        let how_on = ui.ctx().animate_bool(resp.id, *on);
        let bg = blend_color(LINE, accent, how_on);
        let radius = rect.height() * 0.5;
        ui.painter().rect_filled(rect, Rounding::same(radius), bg);

        let knob_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
        ui.painter().circle_filled(
            Pos2::new(knob_x, rect.center().y),
            radius - 3.0,
            Color32::WHITE,
        );

        let lbl_resp = ui.add(
            egui::Label::new(
                egui::RichText::new(label)
                    .font(font_reg(11.5))
                    .color(text_col),
            )
            .sense(Sense::click()),
        );
        if lbl_resp.clicked() {
            *on = !*on;
            changed = true;
        }
    });
    changed
}

#[derive(Clone, Copy)]
pub struct ButtonStyle {
    pub height: f32,
    pub width: Option<f32>,
    pub bg: Color32,
    pub hover_bg: Color32,
    pub text: Color32,
    pub enabled: bool,
}

impl ButtonStyle {
    pub fn primary(accent: Color32, height: f32) -> Self {
        Self {
            height,
            width: None,
            bg: accent,
            hover_bg: blend_color(accent, Color32::WHITE, 0.12),
            text: TEXT,
            enabled: true,
        }
    }

    pub fn secondary(height: f32) -> Self {
        Self {
            height,
            width: None,
            bg: LINE,
            hover_bg: CARD_HOVER,
            text: TEXT,
            enabled: true,
        }
    }

    pub fn width(mut self, w: f32) -> Self {
        self.width = Some(w);
        self
    }

    pub fn bg(mut self, col: Color32) -> Self {
        self.bg = col;
        self
    }

    pub fn hover(mut self, col: Color32) -> Self {
        self.hover_bg = col;
        self
    }

    pub fn text(mut self, col: Color32) -> Self {
        self.text = col;
        self
    }

    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

pub fn styled_button(ui: &mut Ui, text: &str, style: ButtonStyle) -> egui::Response {
    let w = style.width.unwrap_or_else(|| ui.available_width());
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(w.max(24.0), style.height),
        if style.enabled {
            Sense::click()
        } else {
            Sense::hover()
        },
    );

    let fill = if !style.enabled {
        blend_color(CARD, style.bg, 0.45)
    } else if resp.is_pointer_button_down_on() {
        blend_color(style.hover_bg, BG, 0.18)
    } else if resp.hovered() {
        style.hover_bg
    } else {
        style.bg
    };

    let fg = if style.enabled {
        style.text
    } else {
        blend_color(CARD, style.text, 0.55)
    };

    ui.painter().rect_filled(rect, Rounding::same(10.0), fill);
    if style.bg == LINE || style.bg == CARD || style.bg == CARD_HOVER {
        ui.painter()
            .rect_stroke(rect, Rounding::same(10.0), Stroke::new(1.0_f32, BORDER));
    }
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font_bold(12.0), fg);
    let text_pos = rect.center() - galley.size() * 0.5;
    ui.painter().galley(text_pos, galley, fg);

    resp
}

pub fn chip_button(ui: &mut Ui, text: &str, active: bool, accent: Color32) -> egui::Response {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font_bold(11.5), TEXT);
    let size = Vec2::new(galley.size().x + 22.0, 30.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());

    let (bg, border, fg) = if active {
        (
            blend_color(CARD, accent, 0.22),
            blend_color(BORDER, accent, 0.65),
            TEXT,
        )
    } else if resp.hovered() {
        (CARD_HOVER, BORDER, TEXT)
    } else {
        (blend_color(CARD, BG, 0.25), BORDER, SUBTEXT)
    };

    ui.painter()
        .rect(rect, Rounding::same(9.0), bg, Stroke::new(1.0_f32, border));
    let text_pos = rect.center() - galley.size() * 0.5;
    ui.painter().galley(text_pos, galley, fg);
    resp
}

pub struct RadialGauge<'a> {
    pub id: &'a str,
    pub title: &'a str,
    pub value: &'a str,
    pub sub: &'a str,
    pub pct: f64,
    pub color: Color32,
    pub delay_ms: f32,
}

pub fn draw_radial_gauge(ui: &mut Ui, spec: &RadialGauge<'_>, anim: &mut UiAnimState) {
    let dt = ui.input(|i| i.stable_dt);
    let pct = anim.smooth_bar(spec.id, spec.pct as f32, dt, spec.delay_ms);
    let fade = anim.combined_fade(spec.delay_ms, 180.0);

    let desired = Vec2::new(ui.available_width().max(110.0), 108.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::hover());
    let hovered = resp.hovered();

    let border_col = if hovered {
        blend_color(BORDER, spec.color, 0.55)
    } else {
        BORDER
    };
    let bg_col = if hovered {
        blend_color(CARD, spec.color, 0.05)
    } else {
        CARD
    };
    ui.painter().rect(
        rect,
        Rounding::same(14.0),
        bg_col,
        Stroke::new(1.0_f32, border_col),
    );

    let center = Pos2::new(rect.center().x, rect.top() + 50.0);
    let radius = 32.0_f32;
    let start_ang = std::f32::consts::PI * 0.78;
    let total_sweep = std::f32::consts::PI * 1.44;
    let segs = 36usize;

    let mut track_pts = Vec::with_capacity(segs + 1);
    for i in 0..=segs {
        let a = start_ang + total_sweep * (i as f32 / segs as f32);
        track_pts.push(Pos2::new(
            center.x + radius * a.cos(),
            center.y + radius * a.sin(),
        ));
    }
    ui.painter()
        .add(Shape::line(track_pts, Stroke::new(5.5_f32, LINE)));

    let frac = (pct / 100.0).clamp(0.0, 1.0);
    let fill_segs = ((segs as f32 * frac).round() as usize).max(if frac > 0.01 { 2 } else { 0 });
    if fill_segs >= 2 {
        let mut fill_pts = Vec::with_capacity(fill_segs + 1);
        for i in 0..=fill_segs {
            let a = start_ang + total_sweep * frac * (i as f32 / fill_segs as f32);
            fill_pts.push(Pos2::new(
                center.x + radius * a.cos(),
                center.y + radius * a.sin(),
            ));
        }
        ui.painter().add(Shape::line(
            fill_pts.clone(),
            Stroke::new(5.5_f32, spec.color),
        ));
        if let Some(&tip) = fill_pts.last() {
            ui.painter().circle_filled(tip, 2.8, Color32::WHITE);
        }
    }

    let val_g = ui.painter().layout_no_wrap(
        spec.value.to_string(),
        font_bold(15.5),
        blend_color(CARD, TEXT, fade),
    );
    ui.painter().galley(
        Pos2::new(center.x - val_g.size().x * 0.5, center.y - 9.0),
        val_g,
        TEXT,
    );

    let title_g = ui.painter().layout_no_wrap(
        spec.title.to_string(),
        font_bold(9.5),
        blend_color(CARD, DIM, fade),
    );
    ui.painter().galley(
        Pos2::new(center.x - title_g.size().x * 0.5, center.y + 11.0),
        title_g,
        DIM,
    );

    let sub_g = ui.painter().layout_no_wrap(
        spec.sub.to_string(),
        font_reg(10.5),
        blend_color(CARD, SUBTEXT, fade),
    );
    ui.painter().galley(
        Pos2::new(rect.center().x - sub_g.size().x * 0.5, rect.bottom() - 18.0),
        sub_g,
        SUBTEXT,
    );
}

pub fn draw_core_heatmap(ui: &mut Ui, per_cpu: &[f64], lang: Lang, accent: Color32) {
    if per_cpu.is_empty() {
        return;
    }
    let cols = if per_cpu.len() >= 12 {
        8
    } else if per_cpu.len() >= 6 {
        4
    } else {
        per_cpu.len().max(1)
    };
    let rows = per_cpu.len().div_ceil(cols);
    let gap = 6.0_f32;
    let total_w = ui.available_width();
    let tile_w = ((total_w - gap * (cols - 1) as f32) / cols as f32).max(34.0);
    let tile_h = 42.0_f32;

    for r in 0..rows {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for c in 0..cols {
                let idx = r * cols + c;
                if idx >= per_cpu.len() {
                    break;
                }
                let load = per_cpu[idx].clamp(0.0, 100.0) as f32;
                let base_col = if load >= 85.0 {
                    crate::config::CRIT
                } else if load >= 55.0 {
                    crate::config::WARN
                } else if load >= 20.0 {
                    crate::config::OK
                } else {
                    accent
                };

                let intensity = (0.10 + (load / 100.0) * 0.45).clamp(0.10, 0.55);
                let fill = blend_color(BG, base_col, intensity);
                let stroke = blend_color(BORDER, base_col, (load / 100.0).clamp(0.20, 0.85));

                let (rect, resp) =
                    ui.allocate_exact_size(Vec2::new(tile_w, tile_h), Sense::hover());
                ui.painter().rect(
                    rect,
                    Rounding::same(9.0),
                    fill,
                    Stroke::new(1.0_f32, stroke),
                );

                let num_g =
                    ui.painter()
                        .layout_no_wrap(format!("#{}", idx + 1), font_reg(9.5), SUBTEXT);
                ui.painter().galley(
                    Pos2::new(rect.left() + 7.0, rect.top() + 5.0),
                    num_g,
                    SUBTEXT,
                );

                let pct_g =
                    ui.painter()
                        .layout_no_wrap(format!("{:.0}%", load), font_bold(13.0), TEXT);
                ui.painter().galley(
                    Pos2::new(rect.center().x - pct_g.size().x * 0.5, rect.bottom() - 19.0),
                    pct_g,
                    TEXT,
                );

                let tip = format!(
                    "{}: {:.1}%",
                    crate::config::fmt_thread_label(lang, idx),
                    load
                );
                attach_dark_tooltip(resp, &tip);
            }
        });
        if r + 1 < rows {
            ui.add_space(gap);
        }
    }
}
