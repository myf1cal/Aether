use crate::canvas::{rgba_of, Canvas, FontPack, TextStyle};
use crate::config::{
    blend_color, temp_color, tr, Lang, OverlayCorner, OverlayOptions, OverlaySize, Theme, CRIT,
    GREEN, OK, WARN,
};
use crate::fps::FpsCounter;
use crate::sensors::{hr_lang, TelemetrySnapshot};
use parking_lot::{Mutex, RwLock};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Arc;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, KillTimer,
    PostMessageW, PostQuitMessage, RegisterClassW, SetTimer, ShowWindow, SystemParametersInfoW,
    TranslateMessage, MSG, SPI_GETWORKAREA, SW_HIDE, SW_SHOWNOACTIVATE,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WINDOW_EX_STYLE, WM_APP, WM_DESTROY, WM_TIMER, WNDCLASSW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const WM_OV_SET_VISIBLE: u32 = WM_APP + 10;
const WM_OV_REFRESH: u32 = WM_APP + 11;
const WM_OV_SHUTDOWN: u32 = WM_APP + 12;
const TIMER_REPAINT: usize = 1;

const MARGIN_X: i32 = 20;
const MARGIN_Y: i32 = 14;

fn overlay_metrics(size: OverlaySize) -> (i32, i32, f32) {
    match size {
        OverlaySize::Compact => (460, 70, 0.82),
        OverlaySize::Normal => (540, 84, 1.00),
        OverlaySize::Large => (660, 106, 1.24),
    }
}

struct OverlayShared {
    hwnd: AtomicIsize,
    visible: AtomicBool,
    lang: Mutex<Lang>,
    theme: Mutex<Theme>,
    options: Mutex<OverlayOptions>,
    telemetry: Arc<RwLock<TelemetrySnapshot>>,
    fps: FpsCounter,
}

static OV_STATE: Mutex<Option<Arc<OverlayShared>>> = Mutex::new(None);

thread_local! {
    static FONTS: RefCell<Option<FontPack>> = const { RefCell::new(None) };
}

pub struct HudOverlay {
    shared: Arc<OverlayShared>,
}

impl HudOverlay {
    pub fn spawn(
        telemetry: Arc<RwLock<TelemetrySnapshot>>,
        fps: FpsCounter,
        lang: Lang,
        theme: Theme,
        options: OverlayOptions,
    ) -> Self {
        let shared = Arc::new(OverlayShared {
            hwnd: AtomicIsize::new(0),
            visible: AtomicBool::new(false),
            lang: Mutex::new(lang),
            theme: Mutex::new(theme),
            options: Mutex::new(options),
            telemetry,
            fps,
        });

        *OV_STATE.lock() = Some(Arc::clone(&shared));

        let worker = Arc::clone(&shared);
        std::thread::Builder::new()
            .name("aether-hud-overlay".into())
            .spawn(move || run_overlay_loop(worker))
            .ok();

        Self { shared }
    }

    pub fn is_visible(&self) -> bool {
        self.shared.visible.load(Ordering::SeqCst)
    }

    pub fn set_visible(&self, visible: bool) {
        self.shared.visible.store(visible, Ordering::SeqCst);
        let need_fps = visible && self.shared.options.lock().show_fps;
        self.shared.fps.set_active(need_fps);
        let hwnd = self.shared.hwnd.load(Ordering::Relaxed);
        if hwnd != 0 {
            unsafe {
                let _ = PostMessageW(
                    HWND(hwnd),
                    WM_OV_SET_VISIBLE,
                    WPARAM(usize::from(visible)),
                    LPARAM(0),
                );
            }
        }
    }

    pub fn set_options(&self, opts: OverlayOptions) {
        *self.shared.options.lock() = opts;
        self.shared
            .fps
            .set_active(self.is_visible() && opts.show_fps);
        self.request_refresh();
    }

    pub fn toggle(&self) -> bool {
        let next = !self.is_visible();
        self.set_visible(next);
        next
    }

    pub fn set_lang(&self, lang: Lang) {
        *self.shared.lang.lock() = lang;
        self.request_refresh();
    }

    pub fn set_theme(&self, theme: Theme) {
        *self.shared.theme.lock() = theme;
        self.request_refresh();
    }

    fn request_refresh(&self) {
        if !self.is_visible() {
            return;
        }
        let hwnd = self.shared.hwnd.load(Ordering::Relaxed);
        if hwnd != 0 {
            unsafe {
                let _ = PostMessageW(HWND(hwnd), WM_OV_REFRESH, WPARAM(0), LPARAM(0));
            }
        }
    }

    pub fn shutdown(&self) {
        self.shared.visible.store(false, Ordering::SeqCst);
        self.shared.fps.set_active(false);
        let hwnd = self.shared.hwnd.load(Ordering::Relaxed);
        if hwnd != 0 {
            unsafe {
                let _ = PostMessageW(HWND(hwnd), WM_OV_SHUTDOWN, WPARAM(0), LPARAM(0));
            }
        }
    }
}

fn draw_shadowed_spans(
    canvas: &mut Canvas,
    fonts: &FontPack,
    align_right: bool,
    baseline_y: f32,
    spans: &[(&str, f32, bool, [u8; 4])],
) {
    let total_w: f32 = spans
        .iter()
        .map(|(t, sz, b, _)| fonts.measure(t, *sz, *b))
        .sum();
    let x0 = if align_right {
        ((canvas.w - 8) as f32 - total_w).max(4.0)
    } else {
        8.0
    };

    const SHADOW_PASSES: &[(f32, f32, u8)] = &[
        (-1.2, 0.0, 140),
        (1.2, 0.0, 140),
        (0.0, -1.2, 140),
        (0.0, 1.4, 165),
        (1.2, 1.8, 195),
        (-1.0, 1.5, 140),
        (0.0, 2.5, 115),
    ];

    for &(ox, oy, alpha) in SHADOW_PASSES {
        let mut x = x0 + ox;
        for &(t, sz, b, _) in spans {
            x = canvas.draw_text(
                fonts,
                (x, baseline_y + oy),
                t,
                TextStyle::new(sz, b, [0, 0, 0, alpha]),
            );
        }
    }

    let mut x = x0;
    for &(t, sz, b, col) in spans {
        x = canvas.draw_text(fonts, (x, baseline_y), t, TextStyle::new(sz, b, col));
    }
}

fn render_frame(hwnd: HWND, shared: &OverlayShared, fonts: &FontPack) {
    let snap = shared.telemetry.read().clone();
    let fps_snap = shared.fps.snapshot();
    let lang = *shared.lang.lock();
    let theme = *shared.theme.lock();
    let opts = *shared.options.lock();

    let (ov_w, ov_h, scale) = overlay_metrics(opts.size);
    let align_right = matches!(
        opts.corner,
        OverlayCorner::TopRight | OverlayCorner::BottomRight
    );

    let mut canvas = Canvas::new(ov_w, ov_h);
    let lbl_col = [184u8, 190, 202, 235];
    let acc_tint = blend_color(egui::Color32::from_rgb(205, 210, 222), theme.accent(), 0.42);
    let sep_col = [140u8, 146, 160, 170];
    let val_col = [248u8, 249, 252, 255];

    let fps_text = match fps_snap.fps {
        Some(f) if f >= 1.0 => format!("{:.0}", f.round()),
        _ => "--".to_string(),
    };
    let fps_col = match fps_snap.fps {
        Some(f) if f >= 60.0 => rgba_of(GREEN),
        Some(f) if f >= 30.0 => rgba_of(WARN),
        Some(_) => rgba_of(CRIT),
        None => [165, 170, 182, 220],
    };

    let ms_unit = tr(lang, "unit_ms");
    let ft_str = fps_snap
        .frametime_ms
        .map(|ms| format!("{:.1} {}", ms, ms_unit))
        .unwrap_or_default();
    let ping_str = if opts.show_ping {
        snap.ping_ms
            .map(|ms| format!("{:.0} {}", ms, ms_unit))
            .unwrap_or_default()
    } else {
        String::new()
    };
    let ping_col = match snap.ping_ms {
        Some(ms) if ms < 35.0 => rgba_of(GREEN),
        Some(ms) if ms < 80.0 => rgba_of(OK),
        Some(_) => rgba_of(WARN),
        None => lbl_col,
    };
    let ping_lbl = if lang == Lang::RU {
        "ПИНГ "
    } else {
        "PING "
    };

    let mut row1: Vec<(&str, f32, bool, [u8; 4])> = Vec::new();
    if opts.show_fps {
        row1.push(("FPS ", 14.5 * scale, true, rgba_of(acc_tint)));
        row1.push((&fps_text, 28.0 * scale, true, fps_col));
        if !ft_str.is_empty() {
            row1.push(("   ·   ", 14.0 * scale, true, sep_col));
            row1.push((&ft_str, 15.5 * scale, true, val_col));
        }
    }
    if !ping_str.is_empty() {
        if !row1.is_empty() {
            row1.push(("   ·   ", 14.0 * scale, true, sep_col));
        } else {
            row1.push((ping_lbl, 13.5 * scale, true, lbl_col));
        }
        row1.push((&ping_str, 15.5 * scale, true, ping_col));
    }

    let has_row1 = !row1.is_empty();
    if has_row1 {
        draw_shadowed_spans(&mut canvas, fonts, align_right, 32.0 * scale, &row1);
    }

    let na = tr(lang, "na");
    let gpu_val = match snap.gpus.first() {
        Some(g) => match (g.util_pct, g.temp_c) {
            (Some(u), Some(t)) => format!("{:.0}% {:.0}°C", u, t),
            (None, Some(t)) => format!("{:.0}°C", t),
            (Some(u), None) => format!("{:.0}%", u),
            _ => na.to_string(),
        },
        None => na.to_string(),
    };
    let gpu_col = snap
        .gpu_temps
        .values()
        .next()
        .map(|&t| rgba_of(temp_color(t)))
        .unwrap_or(val_col);

    let cpu_lbl = if lang == Lang::RU { "ЦП " } else { "CPU " };
    let cpu_val = snap
        .cpu
        .map(|v| format!("{:.0}%", v))
        .unwrap_or_else(|| na.to_string());
    let cpu_col = match snap.cpu {
        Some(v) if v >= 85.0 => rgba_of(CRIT),
        Some(v) if v >= 65.0 => rgba_of(WARN),
        _ => val_col,
    };

    let ram_lbl = if lang == Lang::RU { "ОЗУ " } else { "RAM " };
    let ram_val = snap
        .mem_pct
        .map(|v| format!("{:.0}%", v))
        .unwrap_or_else(|| na.to_string());
    let ram_col = match snap.mem_pct {
        Some(v) if v >= 90.0 => rgba_of(CRIT),
        Some(v) if v >= 78.0 => rgba_of(WARN),
        _ => val_col,
    };

    let net_val = format!("↓ {}", hr_lang(snap.net_down_rate, lang));

    let mut row2: Vec<(&str, f32, bool, [u8; 4])> = Vec::new();
    let sep_sz = 13.0 * scale;
    let push_sep = |v: &mut Vec<(&str, f32, bool, [u8; 4])>| {
        if !v.is_empty() {
            v.push(("   |   ", sep_sz, false, sep_col));
        }
    };

    if opts.show_gpu {
        row2.push(("GPU ", 13.0 * scale, true, lbl_col));
        row2.push((&gpu_val, 15.0 * scale, true, gpu_col));
    }
    if opts.show_cpu_ram {
        push_sep(&mut row2);
        row2.push((cpu_lbl, 13.0 * scale, true, lbl_col));
        row2.push((&cpu_val, 15.0 * scale, true, cpu_col));
        push_sep(&mut row2);
        row2.push((ram_lbl, 13.0 * scale, true, lbl_col));
        row2.push((&ram_val, 15.0 * scale, true, ram_col));
    }
    if opts.show_net {
        push_sep(&mut row2);
        row2.push((&net_val, 14.0 * scale, true, rgba_of(OK)));
    }

    if !row2.is_empty() {
        let row2_y = if has_row1 { 63.0 * scale } else { 31.0 * scale };
        draw_shadowed_spans(&mut canvas, fonts, align_right, row2_y, &row2);
    }

    let (dst_x, dst_y) = corner_position(opts.corner, ov_w, ov_h);
    shared
        .fps
        .set_overlay_rect(dst_x, dst_y, dst_x + ov_w, dst_y + ov_h);
    canvas.upload_layered(hwnd, dst_x, dst_y);
}

fn corner_position(corner: OverlayCorner, w: i32, h: i32) -> (i32, i32) {
    unsafe {
        let mut work = RECT::default();
        if SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some(&mut work as *mut _ as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
        {
            return match corner {
                OverlayCorner::TopLeft => (work.left + MARGIN_X, work.top + MARGIN_Y),
                OverlayCorner::TopRight => (work.right - w - MARGIN_X, work.top + MARGIN_Y),
                OverlayCorner::BottomLeft => (work.left + MARGIN_X, work.bottom - h - MARGIN_Y),
                OverlayCorner::BottomRight => {
                    (work.right - w - MARGIN_X, work.bottom - h - MARGIN_Y)
                }
            };
        }
    }
    (1200, MARGIN_Y)
}

fn run_overlay_loop(shared: Arc<OverlayShared>) {
    FONTS.with(|f| *f.borrow_mut() = Some(FontPack::load_windows()));

    unsafe {
        let hinstance = GetModuleHandleW(None).unwrap_or_default();
        let class_name: Vec<u16> = "AetherHudOverlayClass\0".encode_utf16().collect();

        let wc = WNDCLASSW {
            lpfnWndProc: Some(overlay_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: PCWSTR(class_name.as_ptr()),
            ..Default::default()
        };
        let _ = RegisterClassW(&wc);

        let ex_style: WINDOW_EX_STYLE =
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;

        let opts = *shared.options.lock();
        let (ov_w, ov_h, _) = overlay_metrics(opts.size);
        let (x, y) = corner_position(opts.corner, ov_w, ov_h);
        let hwnd = CreateWindowExW(
            ex_style,
            PCWSTR(class_name.as_ptr()),
            PCWSTR(class_name.as_ptr()),
            WS_POPUP,
            x,
            y,
            ov_w,
            ov_h,
            None,
            None,
            hinstance,
            None,
        );
        if hwnd.0 == 0 {
            return;
        }

        shared.hwnd.store(hwnd.0, Ordering::SeqCst);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        shared.hwnd.store(0, Ordering::SeqCst);
    }

    FONTS.with(|f| *f.borrow_mut() = None);
}

unsafe extern "system" fn overlay_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_OV_SET_VISIBLE => {
            if wparam.0 != 0 {
                if let Some(shared) = OV_STATE.lock().as_ref().cloned() {
                    FONTS.with(|f| {
                        if let Some(ref fonts) = *f.borrow() {
                            render_frame(hwnd, &shared, fonts);
                        }
                    });
                }
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                SetTimer(hwnd, TIMER_REPAINT, 400, None);
            } else {
                let _ = KillTimer(hwnd, TIMER_REPAINT);
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            LRESULT(0)
        }
        WM_TIMER | WM_OV_REFRESH => {
            if let Some(shared) = OV_STATE.lock().as_ref().cloned() {
                if shared.visible.load(Ordering::Relaxed) {
                    FONTS.with(|f| {
                        if let Some(ref fonts) = *f.borrow() {
                            render_frame(hwnd, &shared, fonts);
                        }
                    });
                }
            }
            LRESULT(0)
        }
        WM_OV_SHUTDOWN => {
            let _ = KillTimer(hwnd, TIMER_REPAINT);
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
