use crate::win_sys;
use parking_lot::Mutex;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone, Default)]
pub struct DiskJunkSizes {
    pub temp: u64,
    pub cache: u64,
    pub recycle: u64,
    pub downloads: u64,
}

#[derive(Debug, Clone, Copy)]
pub struct DiskCleanSelection {
    pub temp: bool,
    pub cache: bool,
    pub recycle: bool,
    pub downloads: bool,
}

impl Default for DiskCleanSelection {
    fn default() -> Self {
        Self {
            temp: true,
            cache: true,
            recycle: false,
            downloads: false,
        }
    }
}

struct CleanupPaths {
    temp_dirs: Vec<PathBuf>,
    cache_dirs: Vec<PathBuf>,
    explorer_cache: PathBuf,
    downloads_dir: PathBuf,
}

fn get_cleanup_paths() -> CleanupPaths {
    let win_dir =
        PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()));
    let local_app = PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default());
    let user_profile = PathBuf::from(std::env::var("USERPROFILE").unwrap_or_default());
    let user_temp = std::env::temp_dir();

    let mut temp_dirs = Vec::new();
    if user_temp.is_dir() {
        temp_dirs.push(user_temp);
    }
    let win_temp = win_dir.join("Temp");
    if win_temp.is_dir() && !temp_dirs.contains(&win_temp) {
        temp_dirs.push(win_temp);
    }

    let mut cache_dirs = Vec::new();
    for sub in [r"SoftwareDistribution\Download", "Prefetch"] {
        let p = win_dir.join(sub);
        if p.is_dir() {
            cache_dirs.push(p);
        }
    }

    let explorer_cache = local_app.join(r"Microsoft\Windows\Explorer");
    let downloads_dir = user_profile.join("Downloads");

    CleanupPaths {
        temp_dirs,
        cache_dirs,
        explorer_cache,
        downloads_dir,
    }
}

fn dir_size(folder: &Path, skip_aether: bool) -> u64 {
    if !folder.is_dir() {
        return 0;
    }
    let mut total = 0u64;
    let Ok(entries) = std::fs::read_dir(folder) else {
        return 0;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if skip_aether && name.starts_with("aether_") {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_file() || meta.file_type().is_symlink() {
            total = total.saturating_add(meta.len());
        } else if meta.is_dir() {
            total = total.saturating_add(dir_size(&entry.path(), false));
        }
    }
    total
}

fn clean_folder_contents(folder: &Path, skip_aether: bool) -> u64 {
    if !folder.is_dir() {
        return 0;
    }
    let mut freed = 0u64;
    let Ok(entries) = std::fs::read_dir(folder) else {
        return 0;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if skip_aether && name.starts_with("aether_") {
            continue;
        }
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_file() || meta.file_type().is_symlink() {
            let sz = meta.len();
            if std::fs::remove_file(&path).is_ok() {
                freed = freed.saturating_add(sz);
            }
        } else if meta.is_dir() {
            let sz = dir_size(&path, false);
            if std::fs::remove_dir_all(&path).is_ok() {
                freed = freed.saturating_add(sz);
            }
        }
    }
    freed
}

pub fn scan_disk_junk() -> DiskJunkSizes {
    let paths = get_cleanup_paths();

    let temp: u64 = paths.temp_dirs.iter().map(|d| dir_size(d, true)).sum();

    let mut cache: u64 = paths.cache_dirs.iter().map(|d| dir_size(d, false)).sum();
    if paths.explorer_cache.is_dir() {
        if let Ok(entries) = std::fs::read_dir(&paths.explorer_cache) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().to_lowercase();
                if name.starts_with("thumbcache_") || name.starts_with("iconcache_") {
                    if let Ok(meta) = entry.metadata() {
                        if meta.is_file() {
                            cache = cache.saturating_add(meta.len());
                        }
                    }
                }
            }
        }
    }

    let recycle = win_sys::query_recycle_bin_size();
    let downloads = dir_size(&paths.downloads_dir, false);

    DiskJunkSizes {
        temp,
        cache,
        recycle,
        downloads,
    }
}

pub fn clean_disk_junk(sel: DiskCleanSelection) -> u64 {
    let paths = get_cleanup_paths();
    let mut freed = 0u64;

    if sel.temp {
        for d in &paths.temp_dirs {
            freed = freed.saturating_add(clean_folder_contents(d, true));
        }
    }

    if sel.cache {
        for d in &paths.cache_dirs {
            freed = freed.saturating_add(clean_folder_contents(d, false));
        }
        if paths.explorer_cache.is_dir() {
            if let Ok(entries) = std::fs::read_dir(&paths.explorer_cache) {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_lowercase();
                    if name.starts_with("thumbcache_") || name.starts_with("iconcache_") {
                        let p = entry.path();
                        if let Ok(meta) = entry.metadata() {
                            if meta.is_file() && std::fs::remove_file(&p).is_ok() {
                                freed = freed.saturating_add(meta.len());
                            }
                        }
                    }
                }
            }
        }
    }

    if sel.recycle {
        freed = freed.saturating_add(win_sys::empty_recycle_bin());
    }

    if sel.downloads {
        freed = freed.saturating_add(clean_folder_contents(&paths.downloads_dir, false));
    }

    freed
}

#[derive(Debug, Clone)]
pub struct FolderUsageItem {
    pub path: String,
    pub label: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, Default)]
pub struct SpaceScanProgress {
    pub drive: String,
    pub done_targets: usize,
    pub total_targets: usize,
    pub scanned_files: u64,
    pub scanned_bytes: u64,
    pub current_folder: String,
    pub top_items: Vec<FolderUsageItem>,
    pub finished: bool,
}

#[cfg(windows)]
fn is_reparse_point(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
    (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0
}

#[cfg(not(windows))]
fn is_reparse_point(meta: &std::fs::Metadata) -> bool {
    meta.file_type().is_symlink()
}

fn dir_size_live(
    root: &Path,
    cancel: &AtomicBool,
    shared_files: &AtomicU64,
    shared_bytes: &AtomicU64,
) -> u64 {
    let mut total = 0u64;
    let mut local_files = 0u64;
    let mut local_bytes = 0u64;
    let mut stack = vec![root.to_path_buf()];
    let mut visited = 0u32;

    while let Some(dir) = stack.pop() {
        visited = visited.wrapping_add(1);
        if visited % 32 == 0 {
            if local_files > 0 {
                shared_files.fetch_add(local_files, Ordering::Relaxed);
                shared_bytes.fetch_add(local_bytes, Ordering::Relaxed);
                local_files = 0;
                local_bytes = 0;
            }
            if cancel.load(Ordering::Relaxed) {
                return total;
            }
        }
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if is_reparse_point(&meta) {
                continue;
            }
            if meta.is_file() {
                let len = meta.len();
                total = total.saturating_add(len);
                local_files += 1;
                local_bytes = local_bytes.saturating_add(len);
            } else if meta.is_dir() {
                stack.push(entry.path());
            }
        }
    }
    if local_files > 0 {
        shared_files.fetch_add(local_files, Ordering::Relaxed);
        shared_bytes.fetch_add(local_bytes, Ordering::Relaxed);
    }
    total
}

/// Parallel heavy-folder analyzer with live progress reporting & incremental top-12 streaming.
pub fn run_drive_space_scan(
    drive_mount: &str,
    cancel: &AtomicBool,
    progress: &Arc<Mutex<Option<SpaceScanProgress>>>,
    egui_ctx: &egui::Context,
) {
    let root = PathBuf::from(drive_mount);
    let Ok(top_entries) = std::fs::read_dir(&root) else {
        *progress.lock() = Some(SpaceScanProgress {
            drive: drive_mount.to_string(),
            finished: true,
            ..Default::default()
        });
        egui_ctx.request_repaint();
        return;
    };

    const EXPAND_ROOTS: &[&str] = &[
        "users",
        "program files",
        "program files (x86)",
        "programdata",
        "games",
    ];
    const SKIP_ROOTS: &[&str] = &["system volume information", "recovery", "perflogs"];

    let mut targets: Vec<(String, PathBuf)> = Vec::new();
    let mut loose_root_bytes = 0u64;

    for entry in top_entries.flatten() {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if is_reparse_point(&meta) {
            continue;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        let low = name.to_lowercase();
        if meta.is_file() {
            loose_root_bytes = loose_root_bytes.saturating_add(meta.len());
            continue;
        }
        if !meta.is_dir() || SKIP_ROOTS.contains(&low.as_str()) {
            continue;
        }

        if EXPAND_ROOTS.contains(&low.as_str()) {
            if let Ok(sub_entries) = std::fs::read_dir(entry.path()) {
                for sub in sub_entries.flatten() {
                    let Ok(smeta) = sub.metadata() else {
                        continue;
                    };
                    if is_reparse_point(&smeta) || !smeta.is_dir() {
                        continue;
                    }
                    let sname = sub.file_name().to_string_lossy().to_string();
                    let slow = sname.to_lowercase();
                    if low == "users"
                        && !matches!(
                            slow.as_str(),
                            "public" | "default" | "default user" | "all users"
                        )
                    {
                        if let Ok(u_entries) = std::fs::read_dir(sub.path()) {
                            for ue in u_entries.flatten() {
                                let Ok(umeta) = ue.metadata() else {
                                    continue;
                                };
                                if is_reparse_point(&umeta) || !umeta.is_dir() {
                                    continue;
                                }
                                let uname = ue.file_name().to_string_lossy().to_string();
                                targets.push((format!(r"{}\{}\{}", name, sname, uname), ue.path()));
                            }
                        }
                    } else {
                        targets.push((format!(r"{}\{}", name, sname), sub.path()));
                    }
                }
            }
        } else {
            targets.push((name, entry.path()));
        }
    }

    let total_targets = targets.len();
    let initial_items = if loose_root_bytes >= 100 * 1024 * 1024 {
        vec![FolderUsageItem {
            path: root.to_string_lossy().to_string(),
            label: drive_mount.to_string(),
            bytes: loose_root_bytes,
        }]
    } else {
        Vec::new()
    };

    *progress.lock() = Some(SpaceScanProgress {
        drive: drive_mount.to_string(),
        done_targets: 0,
        total_targets,
        scanned_files: 0,
        scanned_bytes: loose_root_bytes,
        current_folder: targets.first().map(|(l, _)| l.clone()).unwrap_or_default(),
        top_items: initial_items.clone(),
        finished: total_targets == 0,
    });
    egui_ctx.request_repaint();

    if total_targets == 0 {
        return;
    }

    let next_idx = AtomicUsize::new(0);
    let done_count = AtomicUsize::new(0);
    let shared_files = AtomicU64::new(0);
    let shared_bytes = AtomicU64::new(loose_root_bytes);
    let all_items = Mutex::new(initial_items);
    let workers_done = AtomicBool::new(false);
    let worker_count = 4usize.min(total_targets);

    std::thread::scope(|s| {
        // Periodic lightweight ticker to flush live file/byte counters to UI every 120ms
        let ticker_h = s.spawn(|| {
            while !workers_done.load(Ordering::Relaxed) && !cancel.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(120));
                if let Some(ref mut p) = *progress.lock() {
                    p.scanned_files = shared_files.load(Ordering::Relaxed);
                    p.scanned_bytes = shared_bytes.load(Ordering::Relaxed);
                    p.done_targets = done_count.load(Ordering::Relaxed);
                }
                egui_ctx.request_repaint();
            }
        });

        let mut workers = Vec::with_capacity(worker_count);
        for _ in 0..worker_count {
            workers.push(s.spawn(|| loop {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                if idx >= targets.len() {
                    break;
                }
                let (ref label, ref path) = targets[idx];
                if let Some(ref mut p) = *progress.lock() {
                    p.current_folder = label.clone();
                }

                let bytes = dir_size_live(path, cancel, &shared_files, &shared_bytes);
                if cancel.load(Ordering::Relaxed) {
                    break;
                }

                let done_now = done_count.fetch_add(1, Ordering::SeqCst) + 1;
                let top_snapshot = {
                    let mut guard = all_items.lock();
                    if bytes >= 10 * 1024 * 1024 {
                        guard.push(FolderUsageItem {
                            path: path.to_string_lossy().to_string(),
                            label: label.clone(),
                            bytes,
                        });
                        guard.sort_by_key(|a| std::cmp::Reverse(a.bytes));
                        guard.truncate(12);
                    }
                    guard.clone()
                };

                if let Some(ref mut p) = *progress.lock() {
                    p.done_targets = done_now;
                    p.scanned_files = shared_files.load(Ordering::Relaxed);
                    p.scanned_bytes = shared_bytes.load(Ordering::Relaxed);
                    p.top_items = top_snapshot;
                }
                egui_ctx.request_repaint();
            }));
        }

        for w in workers {
            let _ = w.join();
        }
        workers_done.store(true, Ordering::SeqCst);
        let _ = ticker_h.join();
    });

    if !cancel.load(Ordering::Relaxed) {
        if let Some(ref mut p) = *progress.lock() {
            p.done_targets = total_targets;
            p.scanned_files = shared_files.load(Ordering::Relaxed);
            p.scanned_bytes = shared_bytes.load(Ordering::Relaxed);
            p.top_items = all_items.lock().clone();
            p.current_folder.clear();
            p.finished = true;
        }
        egui_ctx.request_repaint();
    }
}
