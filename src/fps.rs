use parking_lot::Mutex;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, Default)]
pub struct FpsSnapshot {
    pub fps: Option<f64>,
    pub frametime_ms: Option<f64>,
}

pub struct FpsCounter {
    active: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    overlay_rect: Arc<Mutex<(i32, i32, i32, i32)>>,
    snapshot: Arc<Mutex<FpsSnapshot>>,
}

impl Clone for FpsCounter {
    fn clone(&self) -> Self {
        Self {
            active: Arc::clone(&self.active),
            stop: Arc::clone(&self.stop),
            overlay_rect: Arc::clone(&self.overlay_rect),
            snapshot: Arc::clone(&self.snapshot),
        }
    }
}

impl FpsCounter {
    pub fn start() -> Self {
        let active = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let overlay_rect = Arc::new(Mutex::new((0, 0, 0, 0)));
        let snapshot = Arc::new(Mutex::new(FpsSnapshot::default()));

        let t_active = Arc::clone(&active);
        let t_stop = Arc::clone(&stop);
        let t_rect = Arc::clone(&overlay_rect);
        let t_snap = Arc::clone(&snapshot);

        std::thread::Builder::new()
            .name("aether-fps".into())
            .spawn(move || run_dxgi_fps_loop(t_active, t_stop, t_rect, t_snap))
            .ok();

        Self {
            active,
            stop,
            overlay_rect,
            snapshot,
        }
    }

    pub fn set_active(&self, enabled: bool) {
        self.active.store(enabled, Ordering::SeqCst);
        if !enabled {
            *self.snapshot.lock() = FpsSnapshot::default();
        }
    }

    pub fn set_overlay_rect(&self, left: i32, top: i32, right: i32, bottom: i32) {
        *self.overlay_rect.lock() = (left, top, right, bottom);
    }

    pub fn snapshot(&self) -> FpsSnapshot {
        *self.snapshot.lock()
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }
}

#[cfg(windows)]
fn create_duplication() -> Option<(
    windows::Win32::Graphics::Direct3D11::ID3D11Device,
    windows::Win32::Graphics::Dxgi::IDXGIOutputDuplication,
)> {
    use windows::core::Interface;
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_HARDWARE;
    use windows::Win32::Graphics::Direct3D11::{
        D3D11CreateDevice, ID3D11Device, D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION,
    };
    use windows::Win32::Graphics::Dxgi::{IDXGIDevice, IDXGIOutput1};

    unsafe {
        let mut device: Option<ID3D11Device> = None;
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            None,
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            None,
        )
        .ok()?;
        let device = device?;
        let dxgi_dev: IDXGIDevice = device.cast().ok()?;
        let adapter = dxgi_dev.GetAdapter().ok()?;
        let output = adapter.EnumOutputs(0).ok()?;
        let output1: IDXGIOutput1 = output.cast().ok()?;
        let dupl = output1.DuplicateOutput(&device).ok()?;
        Some((device, dupl))
    }
}

#[cfg(windows)]
fn is_only_overlay_dirty(
    dupl: &windows::Win32::Graphics::Dxgi::IDXGIOutputDuplication,
    meta_bytes: u32,
    ov: (i32, i32, i32, i32),
) -> bool {
    use windows::Win32::Foundation::RECT;

    let (ol, ot, or, ob) = ov;
    if or <= ol || ob <= ot || meta_bytes == 0 {
        return false;
    }

    let rect_sz = std::mem::size_of::<RECT>() as u32;
    let max_rects = (meta_bytes / rect_sz).clamp(1, 64) as usize;
    let mut rects = vec![RECT::default(); max_rects];
    let mut req_bytes = 0u32;

    let ok = unsafe {
        dupl.GetFrameDirtyRects(
            (rects.len() * std::mem::size_of::<RECT>()) as u32,
            rects.as_mut_ptr(),
            &mut req_bytes,
        )
    };
    if ok.is_err() || req_bytes == 0 {
        return false;
    }

    let count = (req_bytes as usize) / std::mem::size_of::<RECT>();
    if count == 0 {
        return false;
    }

    let pad = 10;
    rects.iter().take(count).all(|r| {
        r.left >= ol - pad && r.top >= ot - pad && r.right <= or + pad && r.bottom <= ob + pad
    })
}

fn run_dxgi_fps_loop(
    active: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    overlay_rect: Arc<Mutex<(i32, i32, i32, i32)>>,
    snapshot: Arc<Mutex<FpsSnapshot>>,
) {
    use windows::Win32::Graphics::Dxgi::{
        DXGI_ERROR_ACCESS_LOST, DXGI_ERROR_WAIT_TIMEOUT, DXGI_OUTDUPL_FRAME_INFO,
    };

    let mut timestamps: VecDeque<Instant> = VecDeque::with_capacity(512);
    let mut last_commit = Instant::now();

    while !stop.load(Ordering::Relaxed) {
        if !active.load(Ordering::Relaxed) {
            timestamps.clear();
            std::thread::sleep(Duration::from_millis(120));
            continue;
        }

        let Some((_device, dupl)) = create_duplication() else {
            // Retry slowly if desktop session locked or unavailable
            std::thread::sleep(Duration::from_millis(600));
            continue;
        };

        timestamps.clear();
        let mut ema_fps: Option<f64> = None;

        while active.load(Ordering::Relaxed) && !stop.load(Ordering::Relaxed) {
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut res = None;

            let hr = unsafe { dupl.AcquireNextFrame(100, &mut info, &mut res) };
            match hr {
                Ok(()) => {
                    let only_self = if info.LastPresentTime > 0 {
                        let ov = *overlay_rect.lock();
                        is_only_overlay_dirty(&dupl, info.TotalMetadataBufferSize, ov)
                    } else {
                        true
                    };

                    // Release immediately without copying pixel data
                    drop(res);
                    unsafe {
                        let _ = dupl.ReleaseFrame();
                    }

                    if info.LastPresentTime > 0 && !only_self {
                        let now = Instant::now();
                        let count = info.AccumulatedFrames.clamp(1, 32);
                        for _ in 0..count {
                            timestamps.push_back(now);
                        }
                    }
                }
                Err(e) => {
                    let code = e.code();
                    if code == DXGI_ERROR_WAIT_TIMEOUT {
                        // Normal idle timeout
                    } else if code == DXGI_ERROR_ACCESS_LOST {
                        // Mode switch / UAC / exclusive fullscreen transition — recreate cleanly
                        break;
                    } else {
                        std::thread::sleep(Duration::from_millis(150));
                        break;
                    }
                }
            }

            let now = Instant::now();
            let window = Duration::from_secs(1);
            while let Some(&front) = timestamps.front() {
                if now.duration_since(front) > window {
                    timestamps.pop_front();
                } else {
                    break;
                }
            }

            if now.duration_since(last_commit) >= Duration::from_millis(200) {
                last_commit = now;
                let count = timestamps.len();
                if count == 0 {
                    ema_fps = None;
                    *snapshot.lock() = FpsSnapshot::default();
                } else {
                    // Use actual span if < 1s since first sample for snappy initial readout
                    let raw_fps = count as f64;
                    let smoothed = match ema_fps {
                        Some(prev) if (raw_fps - prev).abs() < 25.0 => prev * 0.55 + raw_fps * 0.45,
                        _ => raw_fps,
                    };
                    ema_fps = Some(smoothed);
                    let ft = if smoothed > 0.1 {
                        Some(1000.0 / smoothed)
                    } else {
                        None
                    };
                    *snapshot.lock() = FpsSnapshot {
                        fps: Some(smoothed),
                        frametime_ms: ft,
                    };
                }
            }
        }
    }
}
