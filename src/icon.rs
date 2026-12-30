use crate::config::Theme;
use egui::IconData;

/// Signed distance from point (px, py) to rounded rectangle centered at (cx, cy)
/// with half-extents (hx, hy) and corner radius r. Negative = inside.
#[inline]
fn sd_rounded_box(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - hx + r;
    let qy = (py - cy).abs() - hy + r;
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

/// Distance from point (px, py) to line segment (ax, ay) -> (bx, by).
#[inline]
fn dist_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let vx = bx - ax;
    let vy = by - ay;
    let wx = px - ax;
    let wy = py - ay;
    let len_sq = vx * vx + vy * vy;
    let t = if len_sq > 1e-8 {
        ((wx * vx + wy * vy) / len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let dx = px - (ax + vx * t);
    let dy = py - (ay + vy * t);
    (dx * dx + dy * dy).sqrt()
}

/// Procedurally renders the crisp anti-aliased Aether rounded-square gradient "A" icon
/// at the given square resolution (e.g. 64 or 128), returning RGBA8 bytes.
pub fn render_app_icon_rgba(theme: Theme, size: u32) -> Vec<u8> {
    let (ar, ag, ab) = theme.rgb();
    let top_r = ar as f32;
    let top_g = ag as f32;
    let top_b = ab as f32;
    let bot_r = top_r * 0.52;
    let bot_g = top_g * 0.52;
    let bot_b = top_b * 0.52;

    let mut rgba = vec![0u8; (size * size * 4) as usize];

    // Normalized 512x512 icon geometry
    let scale = 512.0 / size as f32;
    let sub = 4; // 4x4 supersampling for anti-aliased edges
    let inv_sub = 1.0 / sub as f32;
    let inv_samples = 1.0 / (sub * sub) as f32;

    let pad = 28.0_f32;
    let half_box = (512.0 - 2.0 * pad) * 0.5;
    let center = 256.0_f32;
    let corner_r = 128.0_f32;

    let r_leg = 21.0_f32; // half of stroke 42
    let r_bar = 18.0_f32; // half of bar_w 36

    for y in 0..size {
        for x in 0..size {
            let mut acc_r = 0.0_f32;
            let mut acc_g = 0.0_f32;
            let mut acc_b = 0.0_f32;
            let mut acc_a = 0.0_f32;

            for sy in 0..sub {
                let py = (y as f32 + (sy as f32 + 0.5) * inv_sub) * scale;
                let grad_t = ((py - pad) / (512.0 - 2.0 * pad)).clamp(0.0, 1.0);
                let bg_r = top_r + (bot_r - top_r) * grad_t;
                let bg_g = top_g + (bot_g - top_g) * grad_t;
                let bg_b = top_b + (bot_b - top_b) * grad_t;

                for sx in 0..sub {
                    let px = (x as f32 + (sx as f32 + 0.5) * inv_sub) * scale;

                    let d_box =
                        sd_rounded_box(px, py, center, center, half_box, half_box, corner_r);
                    if d_box > 0.0 {
                        continue;
                    }

                    let d_left = dist_segment(px, py, center, 136.0, center - 106.0, 376.0);
                    let d_right = dist_segment(px, py, center, 136.0, center + 106.0, 376.0);
                    let d_bar = dist_segment(px, py, center - 64.0, 296.0, center + 64.0, 296.0);

                    if d_left <= r_leg || d_right <= r_leg || d_bar <= r_bar {
                        acc_r += 255.0;
                        acc_g += 255.0;
                        acc_b += 255.0;
                        acc_a += 1.0;
                    } else {
                        acc_r += bg_r;
                        acc_g += bg_g;
                        acc_b += bg_b;
                        acc_a += 1.0;
                    }
                }
            }

            let alpha = acc_a * inv_samples;
            let idx = ((y * size + x) * 4) as usize;
            if alpha > 0.001 {
                let inv_a = 1.0 / acc_a;
                rgba[idx] = (acc_r * inv_a).round().clamp(0.0, 255.0) as u8;
                rgba[idx + 1] = (acc_g * inv_a).round().clamp(0.0, 255.0) as u8;
                rgba[idx + 2] = (acc_b * inv_a).round().clamp(0.0, 255.0) as u8;
                rgba[idx + 3] = (alpha * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    rgba
}

pub fn create_egui_icon(theme: Theme) -> IconData {
    let size = 64u32;
    IconData {
        rgba: render_app_icon_rgba(theme, size),
        width: size,
        height: size,
    }
}

#[cfg(windows)]
pub fn create_win32_hicon(
    theme: Theme,
    size: u32,
) -> Option<windows::Win32::UI::WindowsAndMessaging::HICON> {
    use std::ptr;
    use windows::Win32::Graphics::Gdi::{
        CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
        DIB_RGB_COLORS,
    };
    use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect, ICONINFO};

    let rgba = render_app_icon_rgba(theme, size);
    let w = size as i32;
    let h = size as i32;

    unsafe {
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w;
        bmi.bmiHeader.biHeight = -h; // top-down DIB
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        bmi.bmiHeader.biCompression = BI_RGB.0;

        let mut bits_ptr: *mut core::ffi::c_void = ptr::null_mut();
        let color_bmp =
            CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0).ok()?;
        if bits_ptr.is_null() {
            let _ = DeleteObject(color_bmp);
            return None;
        }

        // Copy RGBA -> premultiplied BGRA for crisp Windows alpha blending
        let dst = std::slice::from_raw_parts_mut(bits_ptr as *mut u8, (size * size * 4) as usize);
        for i in (0..rgba.len()).step_by(4) {
            let r = rgba[i] as u32;
            let g = rgba[i + 1] as u32;
            let b = rgba[i + 2] as u32;
            let a = rgba[i + 3] as u32;
            dst[i] = ((b * a) / 255) as u8;
            dst[i + 1] = ((g * a) / 255) as u8;
            dst[i + 2] = ((r * a) / 255) as u8;
            dst[i + 3] = a as u8;
        }

        let mask_bmp = CreateBitmap(w, h, 1, 1, None);
        if mask_bmp.is_invalid() {
            let _ = DeleteObject(color_bmp);
            return None;
        }

        let icon_info = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask_bmp,
            hbmColor: color_bmp,
        };

        let hicon = CreateIconIndirect(&icon_info).ok();
        let _ = DeleteObject(color_bmp);
        let _ = DeleteObject(mask_bmp);
        hicon
    }
}
