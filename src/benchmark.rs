use crate::config::app_base_dir;
use crate::sensors::{hb, HardwareSpecs};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::OpenOptions;
use std::hint::black_box;
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BenchEntry {
    pub date: String,
    pub overall: i64,
    pub cpu: i64,
    #[serde(default)]
    pub cpu_detail: String,
    #[serde(default)]
    pub cpu_kops: Option<f64>,
    pub ram: i64,
    #[serde(default)]
    pub ram_detail: String,
    #[serde(default)]
    pub ram_gbs: Option<f64>,
    pub disk: i64,
    #[serde(default)]
    pub disk_detail: String,
    #[serde(default)]
    pub disk_read: Option<f64>,
    #[serde(default)]
    pub disk_write: Option<f64>,
    pub gpu: i64,
    #[serde(default)]
    pub gpu_detail: String,
    #[serde(default)]
    pub gpu_fps: Option<f64>,
    #[serde(default)]
    pub hardware: String,
}

#[derive(Debug, Clone, Default)]
pub struct BenchStats {
    pub count: usize,
    pub avg_overall: f64,
    pub avg_cpu: f64,
    pub avg_ram: f64,
    pub avg_disk: f64,
    pub avg_gpu: f64,
    pub max_overall: f64,
    pub max_cpu: f64,
    pub max_ram: f64,
    pub max_disk: f64,
    pub max_gpu: f64,
    pub avg_cpu_metric: String,
    pub avg_ram_metric: String,
    pub avg_disk_metric: String,
    pub avg_gpu_metric: String,
}

pub fn bench_history_path() -> PathBuf {
    app_base_dir().join("benchmarks.json")
}

pub fn load_bench_history() -> Vec<BenchEntry> {
    let path = bench_history_path();
    if let Ok(raw) = std::fs::read_to_string(path) {
        if let Ok(list) = serde_json::from_str::<Vec<BenchEntry>>(&raw) {
            return list;
        }
    }
    Vec::new()
}

pub fn save_bench_result(entry: BenchEntry) -> Vec<BenchEntry> {
    let mut hist = load_bench_history();
    hist.insert(0, entry);
    hist.truncate(20);
    if let Ok(json) = serde_json::to_string_pretty(&hist) {
        let _ = std::fs::write(bench_history_path(), json);
    }
    hist
}

pub fn clear_bench_history() {
    let path = bench_history_path();
    if path.exists() {
        let _ = std::fs::remove_file(path);
    }
}

fn extract_first_number_before(s: &str, suffix: &str) -> Option<f64> {
    let idx = s.find(suffix)?;
    let prefix = s[..idx].trim_end();
    let num_str = prefix
        .rsplit(|c: char| !c.is_ascii_digit() && c != '.')
        .next()?;
    num_str.parse::<f64>().ok()
}

pub fn analyze_bench_history(hist: &[BenchEntry]) -> Option<BenchStats> {
    if hist.is_empty() {
        return None;
    }

    let n = hist.len() as f64;
    let avg_of = |f: fn(&BenchEntry) -> f64| hist.iter().map(f).sum::<f64>() / n;
    let max_of = |f: fn(&BenchEntry) -> f64| hist.iter().map(f).fold(0.0_f64, f64::max);

    let mut cpu_kops = Vec::new();
    let mut ram_gbs = Vec::new();
    let mut disk_r = Vec::new();
    let mut disk_w = Vec::new();
    let mut gpu_fps = Vec::new();

    for item in hist {
        if let Some(v) = item
            .cpu_kops
            .or_else(|| extract_first_number_before(&item.cpu_detail, "kOps/s"))
        {
            cpu_kops.push(v);
        }
        if let Some(v) = item
            .ram_gbs
            .or_else(|| extract_first_number_before(&item.ram_detail, "GB/s"))
        {
            ram_gbs.push(v);
        }
        if let (Some(r), Some(w)) = (item.disk_read, item.disk_write) {
            disk_r.push(r);
            disk_w.push(w);
        } else {
            if let Some(r_pos) = item.disk_detail.find("R:") {
                if let Some(v) = extract_first_number_before(&item.disk_detail[r_pos..], "MB/s") {
                    disk_r.push(v);
                }
            }
            if let Some(w_pos) = item.disk_detail.find("W:") {
                if let Some(v) = extract_first_number_before(&item.disk_detail[w_pos..], "MB/s") {
                    disk_w.push(v);
                }
            }
        }
        if let Some(v) = item
            .gpu_fps
            .or_else(|| extract_first_number_before(&item.gpu_detail, "FPS"))
        {
            gpu_fps.push(v);
        }
    }

    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;

    Some(BenchStats {
        count: hist.len(),
        avg_overall: avg_of(|e| e.overall as f64),
        avg_cpu: avg_of(|e| e.cpu as f64),
        avg_ram: avg_of(|e| e.ram as f64),
        avg_disk: avg_of(|e| e.disk as f64),
        avg_gpu: avg_of(|e| e.gpu as f64),
        max_overall: max_of(|e| e.overall as f64),
        max_cpu: max_of(|e| e.cpu as f64),
        max_ram: max_of(|e| e.ram as f64),
        max_disk: max_of(|e| e.disk as f64),
        max_gpu: max_of(|e| e.gpu as f64),
        avg_cpu_metric: if !cpu_kops.is_empty() {
            format!("{:.1} kOps/s", mean(&cpu_kops))
        } else {
            String::new()
        },
        avg_ram_metric: if !ram_gbs.is_empty() {
            format!("{:.2} GB/s", mean(&ram_gbs))
        } else {
            String::new()
        },
        avg_disk_metric: if !disk_r.is_empty() && !disk_w.is_empty() {
            format!(
                "R: {:.0} MB/s · W: {:.0} MB/s",
                mean(&disk_r),
                mean(&disk_w)
            )
        } else {
            String::new()
        },
        avg_gpu_metric: if !gpu_fps.is_empty() {
            format!("{:.0} FPS", mean(&gpu_fps))
        } else {
            String::new()
        },
    })
}

fn cpu_worker(duration: Duration, seed: usize) -> u64 {
    let end = Instant::now() + duration;
    let mut payload = Vec::with_capacity(2048);
    let base = b"AetherBenchmarkPayload_2026_x86_64";
    while payload.len() < 2048 {
        payload.extend_from_slice(base);
    }
    payload.truncate(2048);
    payload[0] ^= seed as u8;

    let mut digest: [u8; 32] = Sha256::digest(&payload).into();
    let mut acc: f64 = 1.0001 + (seed as f64) * 0.013;
    let mut ops: u64 = 0;

    while Instant::now() < end {
        for _ in 0..40 {
            // Hash 2 KB buffer mixed with previous digest (realistic crypto + FP load)
            payload[..32].copy_from_slice(&digest);
            digest = Sha256::digest(&payload).into();
            acc = acc.sin() + (acc * 1.1).cos() + 1.5;
        }
        ops += 40;
    }

    black_box(digest);
    black_box(acc);
    ops
}

pub fn run_cpu_bench() -> (i64, String, f64) {
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(4);
    let t0 = Instant::now();
    let total_ops: u64 = std::thread::scope(|s| {
        let handles: Vec<_> = (0..threads)
            .map(|i| s.spawn(move || cpu_worker(Duration::from_millis(1600), i)))
            .collect();
        handles.into_iter().map(|h| h.join().unwrap_or(0)).sum()
    });
    let elapsed = t0.elapsed().as_secs_f64().max(0.1);
    let ops_per_sec = total_ops as f64 / elapsed;
    let kops = ops_per_sec / 1000.0;
    // Calibrated so modern multi-core CPUs score smoothly (~5,000-8,000 pts on 8C/16T)
    let score = (ops_per_sec / 2200.0).round() as i64;
    let kops_round = (kops * 100.0).round() / 100.0;
    (
        score,
        format!("{:.1} kOps/s ({}T)", kops, threads),
        kops_round,
    )
}

pub fn run_ram_bench() -> (i64, String, f64) {
    let size = 64 * 1024 * 1024; // 64 MB
    let mut src: Vec<u8> = (0..size)
        .map(|i: usize| (i.wrapping_mul(31).wrapping_add(17)) as u8)
        .collect();
    let mut dst = vec![0u8; size];

    // Warmup copy (commit physical pages)
    unsafe {
        std::ptr::copy_nonoverlapping(black_box(src.as_ptr()), black_box(dst.as_mut_ptr()), size);
    }
    black_box(dst[0]);

    let passes = 32usize; // 2 GB total transfer
    let t0 = Instant::now();
    for p in 0..passes {
        let idx = (p * 4096) % size;
        src[idx] = src[idx].wrapping_add(1);
        unsafe {
            std::ptr::copy_nonoverlapping(
                black_box(src.as_ptr()),
                black_box(dst.as_mut_ptr()),
                size,
            );
        }
        black_box(dst[idx]);
        black_box(dst.as_ptr());
    }
    let elapsed = t0.elapsed().as_secs_f64().max(0.001);

    let total_gb = (size * passes) as f64 / (1024.0 * 1024.0 * 1024.0);
    let gb_per_sec = total_gb / elapsed;
    let score = (gb_per_sec * 165.0).round() as i64;
    let gbs_round = (gb_per_sec * 100.0).round() / 100.0;
    (score, format!("{:.2} GB/s", gb_per_sec), gbs_round)
}

struct TempFileGuard(PathBuf);
impl Drop for TempFileGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

pub fn run_disk_bench() -> (i64, String, f64, f64) {
    let chunk_size = 4 * 1024 * 1024; // 4 MB
    let chunks_count = 64usize; // 256 MB total
    let mut chunk = vec![0u8; chunk_size];

    let mut state: u64 = 0xA37E_5B1D_2026_9C4F;
    for bytes in chunk.as_chunks_mut::<8>().0 {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        bytes.copy_from_slice(&state.to_ne_bytes());
    }

    let tmp_path = std::env::temp_dir().join("aether_bench_io.tmp");
    let _guard = TempFileGuard(tmp_path.clone());

    let mut write_mb_s = 0.0_f64;
    let mut read_mb_s = 0.0_f64;

    if let Ok(mut f) = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&tmp_path)
    {
        let t0 = Instant::now();
        let mut ok = true;
        for _ in 0..chunks_count {
            if f.write_all(&chunk).is_err() {
                ok = false;
                break;
            }
        }
        let _ = f.flush();
        let _ = f.sync_all();
        if ok {
            let w_time = t0.elapsed().as_secs_f64().max(0.01);
            write_mb_s = 256.0 / w_time;
        }
    }

    if let Ok(mut f) = OpenOptions::new().read(true).open(&tmp_path) {
        let mut read_buf = vec![0u8; chunk_size];
        let mut checksum = 0u64;
        let t1 = Instant::now();
        loop {
            match f.read(&mut read_buf) {
                Ok(0) => break,
                Ok(n) => {
                    checksum = checksum.wrapping_add(read_buf[0] as u64 + read_buf[n - 1] as u64);
                }
                Err(_) => break,
            }
        }
        black_box(checksum);
        let r_time = t1.elapsed().as_secs_f64().max(0.01);
        read_mb_s = 256.0 / r_time;
    }

    let avg_speed = (write_mb_s + read_mb_s) / 2.0;
    let score = (avg_speed * 2.2).round() as i64;
    let r_round = (read_mb_s * 10.0).round() / 10.0;
    let w_round = (write_mb_s * 10.0).round() / 10.0;
    (
        score,
        format!("R: {:.0} MB/s · W: {:.0} MB/s", read_mb_s, write_mb_s),
        r_round,
        w_round,
    )
}

#[cfg(windows)]
fn try_opengl_gpu_bench() -> Option<(i64, String, f64)> {
    use windows::core::{s, w};
    use windows::Win32::Graphics::Gdi::{GetDC, ReleaseDC};
    use windows::Win32::Graphics::OpenGL::{
        glBegin, glClear, glColor3f, glEnd, glFinish, glVertex3f, wglCreateContext,
        wglDeleteContext, wglGetProcAddress, wglMakeCurrent, ChoosePixelFormat, SetPixelFormat,
        SwapBuffers, GL_COLOR_BUFFER_BIT, GL_DEPTH_BUFFER_BIT, GL_TRIANGLES, PFD_DOUBLEBUFFER,
        PFD_DRAW_TO_WINDOW, PFD_SUPPORT_OPENGL, PFD_TYPE_RGBA, PIXELFORMATDESCRIPTOR,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WINDOW_STYLE,
    };

    unsafe {
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            w!("AetherGL"),
            WINDOW_STYLE(0),
            0,
            0,
            640,
            480,
            None,
            None,
            None,
            None,
        );
        if hwnd.0 == 0 {
            return None;
        }

        let hdc = GetDC(hwnd);
        if hdc.is_invalid() {
            let _ = DestroyWindow(hwnd);
            return None;
        }

        let pfd = PIXELFORMATDESCRIPTOR {
            nSize: std::mem::size_of::<PIXELFORMATDESCRIPTOR>() as u16,
            nVersion: 1,
            dwFlags: PFD_DRAW_TO_WINDOW | PFD_SUPPORT_OPENGL | PFD_DOUBLEBUFFER,
            iPixelType: PFD_TYPE_RGBA,
            cColorBits: 32,
            cDepthBits: 24,
            ..Default::default()
        };

        let pf = ChoosePixelFormat(hdc, &pfd);
        if pf == 0 || SetPixelFormat(hdc, pf, &pfd).is_err() {
            ReleaseDC(hwnd, hdc);
            let _ = DestroyWindow(hwnd);
            return None;
        }

        let Ok(hglrc) = wglCreateContext(hdc) else {
            ReleaseDC(hwnd, hdc);
            let _ = DestroyWindow(hwnd);
            return None;
        };

        if wglMakeCurrent(hdc, hglrc).is_err() {
            let _ = wglDeleteContext(hglrc);
            ReleaseDC(hwnd, hdc);
            let _ = DestroyWindow(hwnd);
            return None;
        }

        // Disable VSync on the hidden benchmark context if supported
        if let Some(proc_ptr) = wglGetProcAddress(s!("wglSwapIntervalEXT")) {
            let swap_interval: unsafe extern "system" fn(i32) -> i32 =
                std::mem::transmute(proc_ptr);
            let _ = swap_interval(0);
        }

        let mut frames: u64 = 0;
        let t0 = Instant::now();
        let end_t = t0 + Duration::from_millis(1600);
        while Instant::now() < end_t {
            glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
            glBegin(GL_TRIANGLES);
            for i in 0..600 {
                let v = (i % 100) as f32 * 0.01 - 0.5;
                glColor3f(0.4, 0.5, 0.9);
                glVertex3f(v, 0.5, 0.0);
                glVertex3f(-0.5, v, 0.0);
                glVertex3f(0.5, -v, 0.0);
            }
            glEnd();
            let _ = SwapBuffers(hdc);
            frames += 1;
        }
        glFinish();
        let elapsed = t0.elapsed().as_secs_f64().max(0.1);

        let _ = wglMakeCurrent(None, None);
        let _ = wglDeleteContext(hglrc);
        ReleaseDC(hwnd, hdc);
        let _ = DestroyWindow(hwnd);

        let fps = frames as f64 / elapsed;
        let score = (fps * 12.5).round() as i64;
        let fps_round = (fps * 10.0).round() / 10.0;
        Some((score, format!("{:.0} FPS (OpenGL)", fps), fps_round))
    }
}

pub fn run_gpu_bench() -> (i64, String, f64) {
    #[cfg(windows)]
    if let Some(res) = try_opengl_gpu_bench() {
        return res;
    }

    // Software fallback
    let t0 = Instant::now();
    let mut iters: u64 = 0;
    let mut acc: f64 = 0.0;
    while t0.elapsed() < Duration::from_millis(1500) {
        for i in 0..5000 {
            acc += ((i as f64) * 0.1234).sqrt();
        }
        iters += 5000;
    }
    black_box(acc);
    let fps_eq = iters as f64 / 1000.0;
    let score = (iters as f64 / 1200.0).round() as i64;
    let round_val = (fps_eq * 10.0).round() / 10.0;
    (score, format!("{:.0} kTris/s", fps_eq), round_val)
}

#[derive(Debug, Clone)]
pub struct BenchState {
    pub running: bool,
    pub status_key: &'static str,
    pub target_prog: f32,
    pub error: Option<String>,
    pub history: Vec<BenchEntry>,
}

impl Default for BenchState {
    fn default() -> Self {
        Self {
            running: false,
            status_key: "bench_ready",
            target_prog: 0.0,
            error: None,
            history: load_bench_history(),
        }
    }
}

pub fn start_full_benchmark(
    state: Arc<Mutex<BenchState>>,
    specs: HardwareSpecs,
    egui_ctx: egui::Context,
) {
    {
        let mut s = state.lock();
        if s.running {
            return;
        }
        s.running = true;
        s.status_key = "bench_step_cpu";
        s.target_prog = 0.25;
        s.error = None;
    }
    egui_ctx.request_repaint();

    std::thread::Builder::new()
        .name("aether-bench".into())
        .spawn(move || {
            let (cpu_score, cpu_detail, cpu_kops) = run_cpu_bench();

            {
                let mut s = state.lock();
                s.status_key = "bench_step_ram";
                s.target_prog = 0.50;
            }
            egui_ctx.request_repaint();
            let (ram_score, ram_detail, ram_gbs) = run_ram_bench();

            {
                let mut s = state.lock();
                s.status_key = "bench_step_disk";
                s.target_prog = 0.75;
            }
            egui_ctx.request_repaint();
            let (disk_score, disk_detail, disk_r, disk_w) = run_disk_bench();

            {
                let mut s = state.lock();
                s.status_key = "bench_step_gpu";
                s.target_prog = 0.98;
            }
            egui_ctx.request_repaint();
            let (gpu_score, gpu_detail, gpu_fps) = run_gpu_bench();

            let overall = (cpu_score as f64 * 0.35
                + gpu_score as f64 * 0.35
                + ram_score as f64 * 0.15
                + disk_score as f64 * 0.15)
                .round() as i64;

            let hw_summary = format!(
                "{} · {} · {}",
                specs.cpu_model,
                specs.gpu,
                hb(specs.ram_total as f64)
            );

            let entry = BenchEntry {
                date: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
                overall,
                cpu: cpu_score,
                cpu_detail,
                cpu_kops: Some(cpu_kops),
                ram: ram_score,
                ram_detail,
                ram_gbs: Some(ram_gbs),
                disk: disk_score,
                disk_detail,
                disk_read: Some(disk_r),
                disk_write: Some(disk_w),
                gpu: gpu_score,
                gpu_detail,
                gpu_fps: Some(gpu_fps),
                hardware: hw_summary,
            };

            let hist = save_bench_result(entry);
            {
                let mut s = state.lock();
                s.running = false;
                s.target_prog = 1.0;
                s.status_key = "bench_done";
                s.history = hist;
            }
            egui_ctx.request_repaint();
        })
        .ok();
}
