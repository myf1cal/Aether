use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use egui::Color32;
use windows::Win32::Foundation::{COLORREF, HWND, POINT, SIZE};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, GetDC, ReleaseDC, SelectObject,
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, DIB_RGB_COLORS,
};
use windows::Win32::UI::WindowsAndMessaging::{UpdateLayeredWindow, ULW_ALPHA};

#[derive(Clone, Copy)]
pub struct TextStyle {
    pub size: f32,
    pub bold: bool,
    pub color: [u8; 4],
}

impl TextStyle {
    pub fn new(size: f32, bold: bool, color: [u8; 4]) -> Self {
        Self { size, bold, color }
    }
}

pub struct FontPack {
    reg: Option<FontVec>,
    bold: Option<FontVec>,
}

impl FontPack {
    pub fn load_windows() -> Self {
        let load = |paths: &[&str]| {
            paths.iter().find_map(|p| {
                let bytes = std::fs::read(p).ok()?;
                FontVec::try_from_vec(bytes).ok()
            })
        };
        Self {
            reg: load(&[
                r"C:\Windows\Fonts\segoeui.ttf",
                r"C:\Windows\Fonts\bahnschrift.ttf",
                r"C:\Windows\Fonts\verdana.ttf",
            ]),
            bold: load(&[
                r"C:\Windows\Fonts\segoeuib.ttf",
                r"C:\Windows\Fonts\bahnschrift.ttf",
                r"C:\Windows\Fonts\verdanab.ttf",
            ]),
        }
    }

    fn pick(&self, bold: bool) -> Option<&FontVec> {
        if bold {
            self.bold.as_ref().or(self.reg.as_ref())
        } else {
            self.reg.as_ref().or(self.bold.as_ref())
        }
    }

    pub fn measure(&self, text: &str, size_px: f32, bold: bool) -> f32 {
        let Some(font) = self.pick(bold) else {
            return 0.0;
        };
        let scaled = font.as_scaled(PxScale::from(size_px));
        let mut width = 0.0_f32;
        let mut prev = None;
        for ch in text.chars() {
            let gid = scaled.glyph_id(ch);
            if let Some(p) = prev {
                width += scaled.kern(p, gid);
            }
            width += scaled.h_advance(gid);
            prev = Some(gid);
        }
        width
    }
}

pub struct Canvas {
    pub w: i32,
    pub h: i32,
    pub rgba: Vec<u8>,
}

#[inline]
pub fn rgba_of(c: Color32) -> [u8; 4] {
    [c.r(), c.g(), c.b(), 255]
}

#[inline]
pub fn sd_rounded_rect(px: f32, py: f32, rect: [f32; 4], r: f32) -> f32 {
    let [x0, y0, x1, y1] = rect;
    let cx = (x0 + x1) * 0.5;
    let cy = (y0 + y1) * 0.5;
    let hx = (x1 - x0) * 0.5;
    let hy = (y1 - y0) * 0.5;
    let qx = (px - cx).abs() - hx + r;
    let qy = (py - cy).abs() - hy + r;
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

impl Canvas {
    pub fn new(w: i32, h: i32) -> Self {
        Self {
            w,
            h,
            rgba: vec![0u8; (w * h * 4) as usize],
        }
    }

    #[inline]
    pub fn blend_pixel(&mut self, x: i32, y: i32, src: [u8; 4]) {
        if x < 0 || y < 0 || x >= self.w || y >= self.h || src[3] == 0 {
            return;
        }
        let idx = ((y * self.w + x) * 4) as usize;
        let sa = src[3] as f32 / 255.0;
        let da = self.rgba[idx + 3] as f32 / 255.0;
        let out_a = sa + da * (1.0 - sa);
        if out_a <= 1e-4 {
            return;
        }
        for c in 0..3 {
            let sc = src[c] as f32 / 255.0;
            let dc = self.rgba[idx + c] as f32 / 255.0;
            let oc = (sc * sa + dc * da * (1.0 - sa)) / out_a;
            self.rgba[idx + c] = (oc * 255.0).round().clamp(0.0, 255.0) as u8;
        }
        self.rgba[idx + 3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
    }

    pub fn draw_text(
        &mut self,
        fonts: &FontPack,
        pos: (f32, f32),
        text: &str,
        style: TextStyle,
    ) -> f32 {
        let Some(font) = fonts.pick(style.bold) else {
            return pos.0;
        };
        let scaled = font.as_scaled(PxScale::from(style.size));
        let mut cx = pos.0;
        let mut prev = None;

        for ch in text.chars() {
            let gid = scaled.glyph_id(ch);
            if let Some(p) = prev {
                cx += scaled.kern(p, gid);
            }
            let glyph =
                gid.with_scale_and_position(PxScale::from(style.size), ab_glyph::point(cx, pos.1));
            if let Some(outlined) = font.outline_glyph(glyph) {
                let bounds = outlined.px_bounds();
                outlined.draw(|gx, gy, cov| {
                    let px = bounds.min.x as i32 + gx as i32;
                    let py = bounds.min.y as i32 + gy as i32;
                    let a = (cov.clamp(0.0, 1.0) * (style.color[3] as f32 / 255.0) * 255.0).round()
                        as u8;
                    if a > 0 {
                        self.blend_pixel(
                            px,
                            py,
                            [style.color[0], style.color[1], style.color[2], a],
                        );
                    }
                });
            }
            cx += scaled.h_advance(gid);
            prev = Some(gid);
        }
        cx
    }

    pub fn rounded_rect(&mut self, rect: [f32; 4], r: f32, fill: [u8; 4], border: Option<[u8; 4]>) {
        let [x0, y0, x1, y1] = rect;
        let min_x = (x0.floor() as i32 - 1).max(0);
        let min_y = (y0.floor() as i32 - 1).max(0);
        let max_x = (x1.ceil() as i32 + 1).min(self.w - 1);
        let max_y = (y1.ceil() as i32 + 1).min(self.h - 1);

        for y in min_y..=max_y {
            for x in min_x..=max_x {
                let d = sd_rounded_rect(x as f32 + 0.5, y as f32 + 0.5, rect, r);
                if d < 0.75 {
                    let cov = (0.5 - d).clamp(0.0, 1.0);
                    if fill[3] > 0 {
                        let a = (cov * fill[3] as f32).round() as u8;
                        self.blend_pixel(x, y, [fill[0], fill[1], fill[2], a]);
                    }
                    if let Some(bc) = border {
                        let rim = (1.0 - (d + 0.5).abs()).clamp(0.0, 1.0);
                        if rim > 0.01 && bc[3] > 0 {
                            let ba = (rim * bc[3] as f32).round() as u8;
                            self.blend_pixel(x, y, [bc[0], bc[1], bc[2], ba]);
                        }
                    }
                }
            }
        }
    }

    pub fn line(&mut self, from: (f32, f32), to: (f32, f32), thickness: f32, col: [u8; 4]) {
        let (ax, ay) = from;
        let (bx, by) = to;
        let half = thickness * 0.5;
        let min_x = (ax.min(bx) - half - 1.5).floor() as i32;
        let max_x = (ax.max(bx) + half + 1.5).ceil() as i32;
        let min_y = (ay.min(by) - half - 1.5).floor() as i32;
        let max_y = (ay.max(by) + half + 1.5).ceil() as i32;
        let vx = bx - ax;
        let vy = by - ay;
        let len_sq = vx * vx + vy * vy;

        for y in min_y.max(0)..=max_y.min(self.h - 1) {
            for x in min_x.max(0)..=max_x.min(self.w - 1) {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let t = if len_sq > 1e-6 {
                    (((px - ax) * vx + (py - ay) * vy) / len_sq).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let dx = px - (ax + vx * t);
                let dy = py - (ay + vy * t);
                let dist = (dx * dx + dy * dy).sqrt() - half;
                let cov = (0.5 - dist).clamp(0.0, 1.0);
                if cov > 0.01 {
                    let a = (cov * col[3] as f32).round() as u8;
                    self.blend_pixel(x, y, [col[0], col[1], col[2], a]);
                }
            }
        }
    }

    pub fn upload_layered(&self, hwnd: HWND, dst_x: i32, dst_y: i32) {
        unsafe {
            let screen_dc = GetDC(None);
            let mem_dc = CreateCompatibleDC(screen_dc);

            let mut bmi = BITMAPINFO::default();
            bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bmi.bmiHeader.biWidth = self.w;
            bmi.bmiHeader.biHeight = -self.h; // top-down DIB
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB.0;

            let mut bits_ptr: *mut core::ffi::c_void = std::ptr::null_mut();
            if let Ok(dib) = CreateDIBSection(mem_dc, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0)
            {
                if !bits_ptr.is_null() {
                    let dst = std::slice::from_raw_parts_mut(
                        bits_ptr as *mut u8,
                        (self.w * self.h * 4) as usize,
                    );
                    // UpdateLayeredWindow expects premultiplied BGRA
                    for (src, out) in self
                        .rgba
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .zip(dst.as_chunks_mut::<4>().0.iter_mut())
                    {
                        let a = src[3] as u32;
                        out[0] = ((src[2] as u32 * a) / 255) as u8;
                        out[1] = ((src[1] as u32 * a) / 255) as u8;
                        out[2] = ((src[0] as u32 * a) / 255) as u8;
                        out[3] = a as u8;
                    }

                    let prev = SelectObject(mem_dc, dib);
                    let pt_dst = POINT { x: dst_x, y: dst_y };
                    let sz = SIZE {
                        cx: self.w,
                        cy: self.h,
                    };
                    let pt_src = POINT { x: 0, y: 0 };
                    let blend = BLENDFUNCTION {
                        BlendOp: AC_SRC_OVER as u8,
                        BlendFlags: 0,
                        SourceConstantAlpha: 255,
                        AlphaFormat: AC_SRC_ALPHA as u8,
                    };
                    let _ = UpdateLayeredWindow(
                        hwnd,
                        screen_dc,
                        Some(&pt_dst),
                        Some(&sz),
                        mem_dc,
                        Some(&pt_src),
                        COLORREF(0),
                        Some(&blend),
                        ULW_ALPHA,
                    );
                    SelectObject(mem_dc, prev);
                }
                let _ = DeleteObject(dib);
            }

            let _ = DeleteDC(mem_dc);
            ReleaseDC(None, screen_dc);
        }
    }
}
