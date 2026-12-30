use crate::canvas::{rgba_of, sd_rounded_rect, Canvas, FontPack, TextStyle};
use crate::config::{
    blend_color, tr, Lang, Theme, BORDER, CARD, CARD_HOVER, CRIT, DIM, GREEN, SUBTEXT, TEXT,
};
use crate::overlay::HudOverlay;
use crate::sensors::TelemetrySnapshot;
use parking_lot::{Mutex, RwLock};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::Arc;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, SetFocus, TrackMouseEvent, UnregisterHotKey, MOD_CONTROL, MOD_NOREPEAT,
    MOD_SHIFT, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE,
};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyIcon, DestroyWindow, DispatchMessageW, GetCursorPos,
    GetMessageW, LoadCursorW, PostMessageW, PostQuitMessage, RegisterClassW, SetCursor,
    SetForegroundWindow, ShowWindow, TranslateMessage, HICON, IDC_ARROW, IDC_HAND, MSG, SW_HIDE,
    SW_SHOW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_ACTIVATE, WM_APP, WM_DESTROY, WM_HOTKEY, WM_KEYDOWN,
    WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONUP, WM_SETCURSOR, WNDCLASSW,
    WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const WM_MOUSELEAVE: u32 = 0x02A3;

const WM_TRAY_CALLBACK: u32 = WM_APP + 1;
const WM_TRAY_UPDATE_TIP: u32 = WM_APP + 2;
const WM_TRAY_UPDATE_ICON: u32 = WM_APP + 3;
const WM_TRAY_SHUTDOWN: u32 = WM_APP + 4;
const WM_TRAY_UPDATE_HOTKEYS: u32 = WM_APP + 5;

const ID_TRAY_ICON: u32 = 1001;
const ID_HK_TOGGLE_WIN: i32 = 3001; // Ctrl+Shift+A
const ID_HK_TOGGLE_HUD: i32 = 3002; // Ctrl+Shift+M

const SHADOW_PAD: i32 = 10;
const CARD_W: i32 = 258;
const CARD_H: i32 = 212;
const POPUP_W: i32 = CARD_W + SHADOW_PAD * 2;
const POPUP_H: i32 = CARD_H + SHADOW_PAD * 2;
const HEADER_H: i32 = 50;
const ROW_H: i32 = 36;
const ROW_INSET_X: i32 = 8;

struct TrayShared {
    app_hwnd: AtomicIsize,
    tray_hwnd: AtomicIsize,
    popup_hwnd: AtomicIsize,
    quit_requested: AtomicBool,
    show_requested: AtomicBool,
    toggle_win_requested: AtomicBool,
    hotkeys_enabled: AtomicBool,
    window_hidden: AtomicBool,
    overlay: Mutex<Option<Arc<HudOverlay>>>,
    telemetry: Mutex<Option<Arc<RwLock<TelemetrySnapshot>>>>,
    lang: Mutex<Lang>,
    theme: Mutex<Theme>,
    tooltip: Mutex<String>,
    egui_ctx: egui::Context,
}

static TRAY_STATE: Mutex<Option<Arc<TrayShared>>> = Mutex::new(None);
static CURRENT_TRAY_HICON: AtomicIsize = AtomicIsize::new(0);

struct PopupUi {
    fonts: FontPack,
    hover_idx: Option<usize>,
    tracking_leave: bool,
    x: i32,
    y: i32,
}

thread_local! {
    static POPUP_UI: RefCell<Option<PopupUi>> = const { RefCell::new(None) };
}

pub struct TrayController {
    shared: Arc<TrayShared>,
}

impl TrayController {
    pub fn spawn(
        egui_ctx: egui::Context,
        app_hwnd: isize,
        theme: Theme,
        lang: Lang,
        hotkeys: bool,
    ) -> Self {
        let shared = Arc::new(TrayShared {
            app_hwnd: AtomicIsize::new(app_hwnd),
            tray_hwnd: AtomicIsize::new(0),
            popup_hwnd: AtomicIsize::new(0),
            quit_requested: AtomicBool::new(false),
            show_requested: AtomicBool::new(false),
            toggle_win_requested: AtomicBool::new(false),
            hotkeys_enabled: AtomicBool::new(hotkeys),
            window_hidden: AtomicBool::new(false),
            overlay: Mutex::new(None),
            telemetry: Mutex::new(None),
            lang: Mutex::new(lang),
            theme: Mutex::new(theme),
            tooltip: Mutex::new("Aether".to_string()),
            egui_ctx,
        });

        *TRAY_STATE.lock() = Some(Arc::clone(&shared));

        let worker = Arc::clone(&shared);
        std::thread::Builder::new()
            .name("aether-tray".into())
            .spawn(move || run_tray_loop(worker))
            .ok();

        Self { shared }
    }

    pub fn attach_overlay(&self, overlay: Arc<HudOverlay>) {
        *self.shared.overlay.lock() = Some(overlay);
    }

    pub fn attach_telemetry(&self, telemetry: Arc<RwLock<TelemetrySnapshot>>) {
        *self.shared.telemetry.lock() = Some(telemetry);
    }

    pub fn set_window_hidden(&self, hidden: bool) {
        self.shared.window_hidden.store(hidden, Ordering::SeqCst);
    }

    pub fn update_tooltip(&self, tip: String) {
        {
            let mut guard = self.shared.tooltip.lock();
            if *guard == tip {
                return;
            }
            *guard = tip;
        }
        self.post(WM_TRAY_UPDATE_TIP);
    }

    pub fn update_theme(&self, theme: Theme) {
        *self.shared.theme.lock() = theme;
        self.post(WM_TRAY_UPDATE_ICON);
    }

    pub fn update_lang(&self, lang: Lang) {
        *self.shared.lang.lock() = lang;
    }

    pub fn set_hotkeys_enabled(&self, enabled: bool) {
        self.shared.hotkeys_enabled.store(enabled, Ordering::SeqCst);
        self.post(WM_TRAY_UPDATE_HOTKEYS);
    }

    pub fn take_show_requested(&self) -> bool {
        self.shared.show_requested.swap(false, Ordering::SeqCst)
    }

    pub fn take_toggle_win_requested(&self) -> bool {
        self.shared
            .toggle_win_requested
            .swap(false, Ordering::SeqCst)
    }

    pub fn is_quit_requested(&self) -> bool {
        self.shared.quit_requested.load(Ordering::SeqCst)
    }

    pub fn shutdown(&self) {
        self.post(WM_TRAY_SHUTDOWN);
    }

    fn post(&self, msg: u32) {
        let hwnd = self.shared.tray_hwnd.load(Ordering::Relaxed);
        if hwnd != 0 {
            unsafe {
                let _ = PostMessageW(HWND(hwnd), msg, WPARAM(0), LPARAM(0));
            }
        }
    }
}

fn draw_menu_icon(canvas: &mut Canvas, idx: usize, cx: f32, cy: f32, col: [u8; 4]) {
    let t = 1.5_f32;
    match idx {
        0 => {
            canvas.rounded_rect(
                [cx - 6.0, cy - 5.0, cx + 6.0, cy + 5.0],
                2.2,
                [0; 4],
                Some(col),
            );
            canvas.line((cx - 5.0, cy - 1.8), (cx + 5.0, cy - 1.8), 1.2, col);
        }
        1 => {
            canvas.rounded_rect(
                [cx - 6.5, cy - 4.8, cx + 6.5, cy + 4.8],
                2.0,
                [0; 4],
                Some(col),
            );
            canvas.line((cx + 0.5, cy - 2.0), (cx + 4.2, cy - 2.0), 1.6, col);
            canvas.line((cx + 1.8, cy + 0.6), (cx + 4.2, cy + 0.6), 1.3, col);
        }
        2 => {
            canvas.line((cx + 1.2, cy - 6.0), (cx - 3.6, cy + 0.4), t, col);
            canvas.line((cx - 3.6, cy + 0.4), (cx + 0.8, cy + 0.4), t, col);
            canvas.line((cx + 0.8, cy + 0.4), (cx - 1.4, cy + 6.0), t, col);
        }
        _ => {
            let r = 5.2_f32;
            let segs = 16usize;
            let start = -std::f32::consts::FRAC_PI_2 + 0.55;
            let end = std::f32::consts::TAU - std::f32::consts::FRAC_PI_2 - 0.55;
            for i in 0..segs {
                let a0 = start + (end - start) * (i as f32 / segs as f32);
                let a1 = start + (end - start) * ((i + 1) as f32 / segs as f32);
                canvas.line(
                    (cx + r * a0.cos(), cy + r * a0.sin()),
                    (cx + r * a1.cos(), cy + r * a1.sin()),
                    1.45,
                    col,
                );
            }
            canvas.line((cx, cy - 6.2), (cx, cy - 0.8), 1.6, col);
        }
    }
}

fn item_y_bounds(idx: usize) -> (i32, i32) {
    let base = SHADOW_PAD + HEADER_H + 6;
    match idx {
        0 => (base, base + ROW_H),
        1 => (base + ROW_H, base + ROW_H * 2),
        2 => (base + ROW_H * 2, base + ROW_H * 3),
        _ => (base + ROW_H * 3 + 9, base + ROW_H * 4 + 9),
    }
}

fn hit_test_item(local_x: i32, local_y: i32) -> Option<usize> {
    let left = SHADOW_PAD + ROW_INSET_X;
    let right = SHADOW_PAD + CARD_W - ROW_INSET_X;
    if local_x < left || local_x > right {
        return None;
    }
    (0..4).find(|&idx| {
        let (y0, y1) = item_y_bounds(idx);
        local_y >= y0 && local_y < y1
    })
}

fn render_popup(hwnd: HWND, ui: &PopupUi, shared: &TrayShared) {
    let lang = *shared.lang.lock();
    let theme = *shared.theme.lock();
    let accent = theme.accent();
    let ov_on = shared
        .overlay
        .lock()
        .as_ref()
        .map(|o| o.is_visible())
        .unwrap_or(false);

    let status_line = shared
        .telemetry
        .lock()
        .as_ref()
        .map(|snap_lock| {
            let s = snap_lock.read();
            let mut parts = Vec::new();
            if let Some(c) = s.cpu {
                let lbl = if lang == Lang::RU { "ЦП" } else { "CPU" };
                parts.push(format!("{} {:.0}%", lbl, c));
            }
            if let Some(m) = s.mem_pct {
                let lbl = if lang == Lang::RU { "ОЗУ" } else { "RAM" };
                parts.push(format!("{} {:.0}%", lbl, m));
            }
            if let Some(&gt) = s.gpu_temps.values().next() {
                parts.push(format!("GPU {:.0}°C", gt));
            }
            parts.join("  ·  ")
        })
        .unwrap_or_default();

    let mut canvas = Canvas::new(POPUP_W, POPUP_H);
    let card_rect = [
        SHADOW_PAD as f32,
        SHADOW_PAD as f32,
        (SHADOW_PAD + CARD_W) as f32,
        (SHADOW_PAD + CARD_H) as f32,
    ];
    let radius = 12.0_f32;

    for y in 0..POPUP_H {
        for x in 0..POPUP_W {
            let d = sd_rounded_rect(x as f32 + 0.5, y as f32 + 0.5 - 2.0, card_rect, radius);
            if d > 0.0 && d < SHADOW_PAD as f32 {
                let t = 1.0 - (d / SHADOW_PAD as f32);
                let alpha = (t * t * 110.0).round().clamp(0.0, 255.0) as u8;
                if alpha > 0 {
                    canvas.blend_pixel(x, y, [0, 0, 0, alpha]);
                }
            }
        }
    }

    canvas.rounded_rect(
        card_rect,
        radius,
        rgba_of(CARD),
        Some(rgba_of(blend_color(BORDER, accent, 0.22))),
    );

    let icon_sz = 22u32;
    let icon_px = crate::icon::render_app_icon_rgba(theme, icon_sz);
    let icon_ox = SHADOW_PAD + 14;
    let icon_oy = SHADOW_PAD + 14;
    for iy in 0..icon_sz {
        for ix in 0..icon_sz {
            let si = ((iy * icon_sz + ix) * 4) as usize;
            canvas.blend_pixel(
                icon_ox + ix as i32,
                icon_oy + iy as i32,
                [
                    icon_px[si],
                    icon_px[si + 1],
                    icon_px[si + 2],
                    icon_px[si + 3],
                ],
            );
        }
    }

    let hdr_tx = (SHADOW_PAD + 44) as f32;
    canvas.draw_text(
        &ui.fonts,
        (hdr_tx, (SHADOW_PAD + 24) as f32),
        "Aether",
        TextStyle::new(14.0, true, rgba_of(TEXT)),
    );
    if !status_line.is_empty() {
        canvas.draw_text(
            &ui.fonts,
            (hdr_tx, (SHADOW_PAD + 40) as f32),
            &status_line,
            TextStyle::new(10.5, false, rgba_of(DIM)),
        );
    }

    for div_y in [
        SHADOW_PAD + HEADER_H,
        SHADOW_PAD + HEADER_H + 6 + ROW_H * 3 + 4,
    ] {
        for x in (SHADOW_PAD + 10)..(SHADOW_PAD + CARD_W - 10) {
            canvas.blend_pixel(x, div_y, rgba_of(BORDER));
        }
    }

    let labels = [
        tr(lang, "tray_show"),
        tr(lang, "mini_hud"),
        tr(lang, "btn_trim_ram"),
        tr(lang, "tray_quit"),
    ];

    for (idx, label) in labels.iter().enumerate() {
        let (ry0, ry1) = item_y_bounds(idx);
        let hovered = ui.hover_idx == Some(idx);
        let is_quit = idx == 3;

        if hovered {
            let h_bg = if is_quit {
                blend_color(CARD, CRIT, 0.16)
            } else {
                blend_color(CARD_HOVER, accent, 0.14)
            };
            let h_border = if is_quit {
                blend_color(BORDER, CRIT, 0.45)
            } else {
                blend_color(BORDER, accent, 0.42)
            };
            canvas.rounded_rect(
                [
                    (SHADOW_PAD + ROW_INSET_X) as f32,
                    (ry0 + 1) as f32,
                    (SHADOW_PAD + CARD_W - ROW_INSET_X) as f32,
                    (ry1 - 1) as f32,
                ],
                8.0,
                rgba_of(h_bg),
                Some(rgba_of(h_border)),
            );
        }

        let icon_col = if is_quit {
            if hovered {
                CRIT
            } else {
                SUBTEXT
            }
        } else if idx == 0 {
            accent
        } else if idx == 1 && ov_on {
            GREEN
        } else if hovered {
            TEXT
        } else {
            SUBTEXT
        };

        let text_col = if is_quit && hovered {
            CRIT
        } else if idx == 0 || hovered {
            TEXT
        } else {
            SUBTEXT
        };

        let cy = (ry0 + ry1) as f32 * 0.5;
        draw_menu_icon(
            &mut canvas,
            idx,
            (SHADOW_PAD + 26) as f32,
            cy,
            rgba_of(icon_col),
        );
        canvas.draw_text(
            &ui.fonts,
            ((SHADOW_PAD + 44) as f32, cy + 4.5),
            label,
            TextStyle::new(12.5, idx == 0 || hovered, rgba_of(text_col)),
        );

        if idx == 0 {
            let hk = "Ctrl+Shift+A";
            let hw = ui.fonts.measure(hk, 10.0, false);
            canvas.draw_text(
                &ui.fonts,
                ((SHADOW_PAD + CARD_W - 16) as f32 - hw, cy + 3.5),
                hk,
                TextStyle::new(10.0, false, rgba_of(DIM)),
            );
        } else if idx == 1 {
            let badge = if ov_on {
                tr(lang, "hud_on_badge")
            } else {
                tr(lang, "hud_off_badge")
            };
            let bcol = if ov_on { GREEN } else { DIM };
            let bw = ui.fonts.measure(badge, 10.0, true);
            let px1 = (SHADOW_PAD + CARD_W - 15) as f32;
            let px0 = px1 - (bw + 14.0);
            canvas.rounded_rect(
                [px0, cy - 9.0, px1, cy + 9.0],
                9.0,
                rgba_of(blend_color(CARD, bcol, 0.16)),
                Some(rgba_of(blend_color(CARD, bcol, 0.42))),
            );
            canvas.draw_text(
                &ui.fonts,
                (px0 + 7.0, cy + 3.5),
                badge,
                TextStyle::new(10.0, true, rgba_of(bcol)),
            );
        }
    }

    canvas.upload_layered(hwnd, ui.x, ui.y);
}

fn popup_origin(cursor: POINT) -> (i32, i32) {
    unsafe {
        let hmon = MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            let mon = mi.rcMonitor;
            let mut x = cursor.x - 16;
            let mut y = cursor.y - POPUP_H + SHADOW_PAD - 6;

            if x + POPUP_W > mon.right - 4 {
                x = mon.right - POPUP_W - 4;
            }
            if x < mon.left + 4 {
                x = mon.left + 4;
            }
            if y < mon.top + 4 {
                y = cursor.y + 6 - SHADOW_PAD;
            }
            if y + POPUP_H > mon.bottom - 4 {
                y = mon.bottom - POPUP_H - 4;
            }
            return (x, y);
        }
    }
    (cursor.x - 20, cursor.y - POPUP_H)
}

fn show_popup_menu() {
    let Some(shared) = TRAY_STATE.lock().as_ref().cloned() else {
        return;
    };
    let popup_raw = shared.popup_hwnd.load(Ordering::Relaxed);
    if popup_raw == 0 {
        return;
    }
    let popup_hwnd = HWND(popup_raw);

    let mut pt = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut pt);
    }
    let (px, py) = popup_origin(pt);

    POPUP_UI.with(|cell| {
        if let Some(ref mut ui) = *cell.borrow_mut() {
            ui.hover_idx = None;
            ui.tracking_leave = false;
            ui.x = px;
            ui.y = py;
            render_popup(popup_hwnd, ui, &shared);
        }
    });

    unsafe {
        let _ = ShowWindow(popup_hwnd, SW_SHOW);
        let _ = SetForegroundWindow(popup_hwnd);
        let _ = SetFocus(popup_hwnd);
    }
}

fn hide_popup_menu(hwnd: HWND) {
    POPUP_UI.with(|cell| {
        if let Some(ref mut ui) = *cell.borrow_mut() {
            ui.hover_idx = None;
            ui.tracking_leave = false;
        }
    });
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

fn execute_menu_action(idx: usize) {
    match idx {
        0 => trigger_open(),
        1 => trigger_toggle_overlay(),
        2 => {
            std::thread::Builder::new()
                .name("aether-tray-ram-trim".into())
                .spawn(|| {
                    let _ = crate::win_sys::empty_all_working_sets();
                })
                .ok();
        }
        3 => trigger_quit(),
        _ => {}
    }
}

unsafe extern "system" fn popup_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ACTIVATE => {
            if (wparam.0 & 0xffff) == 0 {
                hide_popup_menu(hwnd);
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 == VK_ESCAPE.0 as usize {
                hide_popup_menu(hwnd);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let lx = (lparam.0 & 0xffff) as i16 as i32;
            let ly = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
            let new_hover = hit_test_item(lx, ly);

            let mut need_redraw = false;
            POPUP_UI.with(|cell| {
                if let Some(ref mut ui) = *cell.borrow_mut() {
                    if !ui.tracking_leave {
                        let mut tme = TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        let _ = TrackMouseEvent(&mut tme);
                        ui.tracking_leave = true;
                    }
                    if ui.hover_idx != new_hover {
                        ui.hover_idx = new_hover;
                        need_redraw = true;
                    }
                }
            });

            if need_redraw {
                if let Some(shared) = TRAY_STATE.lock().as_ref().cloned() {
                    POPUP_UI.with(|cell| {
                        if let Some(ref ui) = *cell.borrow() {
                            render_popup(hwnd, ui, &shared);
                        }
                    });
                }
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            let mut need_redraw = false;
            POPUP_UI.with(|cell| {
                if let Some(ref mut ui) = *cell.borrow_mut() {
                    ui.tracking_leave = false;
                    if ui.hover_idx.is_some() {
                        ui.hover_idx = None;
                        need_redraw = true;
                    }
                }
            });
            if need_redraw {
                if let Some(shared) = TRAY_STATE.lock().as_ref().cloned() {
                    POPUP_UI.with(|cell| {
                        if let Some(ref ui) = *cell.borrow() {
                            render_popup(hwnd, ui, &shared);
                        }
                    });
                }
            }
            LRESULT(0)
        }
        WM_SETCURSOR => {
            let over_item = POPUP_UI.with(|cell| {
                cell.borrow()
                    .as_ref()
                    .map(|u| u.hover_idx.is_some())
                    .unwrap_or(false)
            });
            if let Ok(hcur) = LoadCursorW(None, if over_item { IDC_HAND } else { IDC_ARROW }) {
                SetCursor(hcur);
                return LRESULT(1);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_LBUTTONUP => {
            let lx = (lparam.0 & 0xffff) as i16 as i32;
            let ly = ((lparam.0 >> 16) & 0xffff) as i16 as i32;
            let clicked = hit_test_item(lx, ly);
            hide_popup_menu(hwnd);
            if let Some(idx) = clicked {
                execute_menu_action(idx);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn fill_tip(dst: &mut [u16; 128], text: &str) {
    dst.fill(0);
    for (i, ch) in text.encode_utf16().take(127).enumerate() {
        dst[i] = ch;
    }
}

unsafe fn sync_hotkeys(hwnd: HWND, enable: bool) {
    let _ = UnregisterHotKey(hwnd, ID_HK_TOGGLE_WIN);
    let _ = UnregisterHotKey(hwnd, ID_HK_TOGGLE_HUD);
    if enable {
        let mods = MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT;
        let _ = RegisterHotKey(hwnd, ID_HK_TOGGLE_WIN, mods, b'A' as u32);
        let _ = RegisterHotKey(hwnd, ID_HK_TOGGLE_HUD, mods, b'M' as u32);
    }
}

fn run_tray_loop(shared: Arc<TrayShared>) {
    POPUP_UI.with(|c| {
        *c.borrow_mut() = Some(PopupUi {
            fonts: FontPack::load_windows(),
            hover_idx: None,
            tracking_leave: false,
            x: 0,
            y: 0,
        });
    });

    unsafe {
        let hinstance = GetModuleHandleW(None).unwrap_or_default();
        let tray_cls: Vec<u16> = "AetherTrayHiddenWindowClass\0".encode_utf16().collect();
        let popup_cls: Vec<u16> = "AetherTrayDarkPopupClass\0".encode_utf16().collect();

        let _ = RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(tray_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: PCWSTR(tray_cls.as_ptr()),
            ..Default::default()
        });
        let _ = RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(popup_wnd_proc),
            hInstance: hinstance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: PCWSTR(popup_cls.as_ptr()),
            ..Default::default()
        });

        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(tray_cls.as_ptr()),
            PCWSTR(tray_cls.as_ptr()),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            None,
            None,
            hinstance,
            None,
        );
        if hwnd.0 == 0 {
            return;
        }

        let popup_hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            PCWSTR(popup_cls.as_ptr()),
            PCWSTR(popup_cls.as_ptr()),
            WS_POPUP,
            0,
            0,
            POPUP_W,
            POPUP_H,
            None,
            None,
            hinstance,
            None,
        );

        shared.tray_hwnd.store(hwnd.0, Ordering::SeqCst);
        shared.popup_hwnd.store(popup_hwnd.0, Ordering::SeqCst);
        sync_hotkeys(hwnd, shared.hotkeys_enabled.load(Ordering::Relaxed));

        let initial_theme = *shared.theme.lock();
        let hicon = crate::icon::create_win32_hicon(initial_theme, 32).unwrap_or_default();
        CURRENT_TRAY_HICON.store(hicon.0, Ordering::SeqCst);

        let mut nid = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: ID_TRAY_ICON,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
            uCallbackMessage: WM_TRAY_CALLBACK,
            hIcon: hicon,
            ..Default::default()
        };
        fill_tip(&mut nid.szTip, &shared.tooltip.lock());
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        sync_hotkeys(hwnd, false);
        if popup_hwnd.0 != 0 {
            let _ = DestroyWindow(popup_hwnd);
        }

        let del = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: ID_TRAY_ICON,
            ..Default::default()
        };
        let _ = Shell_NotifyIconW(NIM_DELETE, &del);

        let old_icon = CURRENT_TRAY_HICON.swap(0, Ordering::SeqCst);
        if old_icon != 0 {
            let _ = DestroyIcon(HICON(old_icon));
        }
        shared.tray_hwnd.store(0, Ordering::SeqCst);
        shared.popup_hwnd.store(0, Ordering::SeqCst);
    }

    POPUP_UI.with(|c| *c.borrow_mut() = None);
}

unsafe extern "system" fn tray_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_TRAY_CALLBACK => {
            match (lparam.0 & 0xffff) as u32 {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => trigger_open(),
                WM_RBUTTONUP => show_popup_menu(),
                _ => {}
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            match wparam.0 as i32 {
                ID_HK_TOGGLE_WIN => trigger_toggle_window(),
                ID_HK_TOGGLE_HUD => trigger_toggle_overlay(),
                _ => {}
            }
            LRESULT(0)
        }
        WM_TRAY_UPDATE_TIP => {
            if let Some(ref state) = *TRAY_STATE.lock() {
                let mut nid = NOTIFYICONDATAW {
                    cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: hwnd,
                    uID: ID_TRAY_ICON,
                    uFlags: NIF_TIP,
                    ..Default::default()
                };
                fill_tip(&mut nid.szTip, &state.tooltip.lock());
                let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
            }
            LRESULT(0)
        }
        WM_TRAY_UPDATE_ICON => {
            let theme = TRAY_STATE.lock().as_ref().map(|s| *s.theme.lock());
            if let Some(theme) = theme {
                if let Some(new_icon) = crate::icon::create_win32_hicon(theme, 32) {
                    let nid = NOTIFYICONDATAW {
                        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                        hWnd: hwnd,
                        uID: ID_TRAY_ICON,
                        uFlags: NIF_ICON,
                        hIcon: new_icon,
                        ..Default::default()
                    };
                    let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
                    let prev = CURRENT_TRAY_HICON.swap(new_icon.0, Ordering::SeqCst);
                    if prev != 0 {
                        let _ = DestroyIcon(HICON(prev));
                    }
                }
            }
            LRESULT(0)
        }
        WM_TRAY_UPDATE_HOTKEYS => {
            let enabled = TRAY_STATE
                .lock()
                .as_ref()
                .map(|s| s.hotkeys_enabled.load(Ordering::Relaxed))
                .unwrap_or(false);
            sync_hotkeys(hwnd, enabled);
            LRESULT(0)
        }
        WM_TRAY_SHUTDOWN => {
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

fn trigger_open() {
    if let Some(state) = TRAY_STATE.lock().as_ref().cloned() {
        let app_hwnd = state.app_hwnd.load(Ordering::Relaxed);
        state.show_requested.store(true, Ordering::SeqCst);
        state.window_hidden.store(false, Ordering::SeqCst);
        crate::win_sys::show_and_focus_window(app_hwnd);
        state
            .egui_ctx
            .send_viewport_cmd(egui::ViewportCommand::Visible(true));
        state
            .egui_ctx
            .send_viewport_cmd(egui::ViewportCommand::Focus);
        state.egui_ctx.request_repaint();
    }
}

fn trigger_toggle_window() {
    if let Some(state) = TRAY_STATE.lock().as_ref().cloned() {
        if state.window_hidden.load(Ordering::SeqCst) {
            trigger_open();
        } else {
            state.toggle_win_requested.store(true, Ordering::SeqCst);
            state.egui_ctx.request_repaint();
        }
    }
}

fn trigger_toggle_overlay() {
    if let Some(state) = TRAY_STATE.lock().as_ref().cloned() {
        if let Some(ov) = state.overlay.lock().as_ref().cloned() {
            ov.toggle();
        }
        state.egui_ctx.request_repaint();
    }
}

fn trigger_quit() {
    if let Some(state) = TRAY_STATE.lock().as_ref().cloned() {
        let app_hwnd = state.app_hwnd.load(Ordering::Relaxed);
        state.quit_requested.store(true, Ordering::SeqCst);
        state.window_hidden.store(false, Ordering::SeqCst);
        crate::win_sys::show_and_focus_window(app_hwnd);
        state
            .egui_ctx
            .send_viewport_cmd(egui::ViewportCommand::Close);
        state.egui_ctx.request_repaint();
    }
}
