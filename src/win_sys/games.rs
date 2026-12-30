use super::{enum_reg_subkeys, read_reg_string_root, to_wide};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameSource {
    Recent,
    Steam,
    Epic,
    Custom,
}

#[derive(Debug, Clone)]
pub struct DiscoveredGame {
    pub title: String,
    pub exe_name: String,
    pub exe_path: String,
    pub source: GameSource,
}

pub fn is_excluded_non_game_exe(exe_lower: &str) -> bool {
    const EXCLUDED_EXACT: &[&str] = &[
        "aether.exe",
        "explorer.exe",
        "dwm.exe",
        "csrss.exe",
        "svchost.exe",
        "taskmgr.exe",
        "audiodg.exe",
        "msmpeng.exe",
        "nvcontainer.exe",
        "nvidia share.exe",
        "nvidia overlay.exe",
        "nvidia web helper.exe",
        "nvdisplay.container.exe",
        "geforceexperience.exe",
        "nvidia app.exe",
        "brave.exe",
        "chrome.exe",
        "msedge.exe",
        "msedgewebview2.exe",
        "firefox.exe",
        "opera.exe",
        "opera_gx.exe",
        "vivaldi.exe",
        "browser.exe",
        "yandex.exe",
        "discord.exe",
        "update.exe",
        "telegram.exe",
        "spotify.exe",
        "vlc.exe",
        "mpv.exe",
        "potplayermini64.exe",
        "obs64.exe",
        "obs32.exe",
        "steam.exe",
        "steamwebhelper.exe",
        "steamservice.exe",
        "gameoverlayui.exe",
        "epicgameslauncher.exe",
        "epicwebhelper.exe",
        "riotclientservices.exe",
        "riotclientux.exe",
        "riotclientuxrender.exe",
        "battle.net.exe",
        "agent.exe",
        "eadesktop.exe",
        "eabackgroundservice.exe",
        "upc.exe",
        "galaxyclient.exe",
        "playnite.desktopapp.exe",
        "wallpaper32.exe",
        "wallpaper64.exe",
        "ui32.exe",
        "code.exe",
        "devenv.exe",
        "idea64.exe",
        "notepad.exe",
        "notepad++.exe",
        "windowsterminal.exe",
        "powershell.exe",
        "cmd.exe",
        "conhost.exe",
        "python.exe",
        "pythonw.exe",
        "searchhost.exe",
        "shellexperiencehost.exe",
        "startmenuexperiencehost.exe",
        "applicationframehost.exe",
        "runtimebroker.exe",
        "lockapp.exe",
        "textinputhost.exe",
        "snippingtool.exe",
        "screenclippinghost.exe",
        "sharex.exe",
        "smooth.exe",
        "msiafterburner.exe",
        "rtss.exe",
        "librehardwaremonitor.exe",
        "openhardwaremonitor.exe",
        "hwinfo64.exe",
        "cpu-z.exe",
        "gpu-z.exe",
        "7zfm.exe",
        "winrar.exe",
        "qbittorrent.exe",
        "utorrent.exe",
        "anydesk.exe",
        "teamviewer.exe",
        "parsec.exe",
        "parsecd.exe",
        "zoom.exe",
        "skype.exe",
        "teams.exe",
        "ms-teams.exe",
        "slack.exe",
        "notion.exe",
        "obsidian.exe",
        "photoshop.exe",
        "afterfx.exe",
        "premiere pro.exe",
        "blender.exe",
        "resolve.exe",
        "soundpad.exe",
        "losslessscaling.exe",
        "voicemeeter.exe",
        "voicemeeterpro.exe",
        "voicemeeter8.exe",
    ];
    if EXCLUDED_EXACT.contains(&exe_lower) {
        return true;
    }
    const EXCLUDED_SUBSTR: &[&str] = &[
        "unins",
        "uninstall",
        "crashhandler",
        "crashreporter",
        "crashpad",
        "unitycrashhandler",
        "ue4prereq",
        "ueprereq",
        "vc_redist",
        "vcredist",
        "dxsetup",
        "directx",
        "easyanticheat",
        "battleye",
        "beservice",
        "beclient",
        "webview",
        "updater",
        "installer",
        "setup.exe",
        "redist",
        "cefprocess",
        "subprocess",
        "dedicatedserver",
    ];
    EXCLUDED_SUBSTR.iter().any(|sub| exe_lower.contains(sub))
}

fn is_excluded_non_game_path(path_lower: &str) -> bool {
    const BAD_PATH_PARTS: &[&str] = &[
        "\\windows\\",
        "\\nvidia corporation\\",
        "\\google\\chrome",
        "\\bravesoftware\\",
        "\\microsoft\\edge",
        "\\mozilla firefox\\",
        "\\discord\\",
        "\\obs-studio\\",
        "\\microsoft vs code\\",
        "\\telegram desktop\\",
        "\\spotify\\",
        "\\videolan\\",
        "\\windowsapps\\microsoft.",
        "\\system32\\",
        "\\syswow64\\",
    ];
    BAD_PATH_PARTS.iter().any(|p| path_lower.contains(p))
}

fn prettify_game_title(raw_title: Option<&str>, exe_path: &str, exe_name: &str) -> String {
    if let Some(t) = raw_title {
        let trimmed = t.trim();
        if !trimmed.is_empty()
            && !trimmed.to_lowercase().ends_with(".exe")
            && !trimmed.contains('\\')
        {
            return trimmed.to_string();
        }
    }

    let path_norm = exe_path.replace('/', "\\");
    let path_low = path_norm.to_lowercase();
    if (exe_name == "javaw.exe" || exe_name == "java.exe")
        && (path_low.contains("minecraft")
            || path_low.contains("mojang")
            || path_low.contains("tlauncher")
            || path_low.contains("prism")
            || path_low.contains("modrinth")
            || path_low.contains("curseforge")
            || path_low.contains("lunar")
            || path_low.contains("badlion"))
    {
        return "Minecraft".to_string();
    }
    for marker in [
        "\\steamapps\\common\\",
        "\\epic games\\",
        "\\riot games\\",
        "\\gog games\\",
        "\\games\\",
    ] {
        if let Some(idx) = path_low.find(marker) {
            let rest = &path_norm[idx + marker.len()..];
            if let Some(folder) = rest.split('\\').next() {
                let f = folder.trim();
                if !f.is_empty() {
                    return f.to_string();
                }
            }
        }
    }

    let stem = Path::new(exe_name)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| exe_name.to_string());
    let cleaned = stem
        .replace("-Win64-Shipping", "")
        .replace("-win64-shipping", "")
        .replace("_Win64", "")
        .replace("_win64", "")
        .replace(['_', '-'], " ");
    let cleaned = cleaned.trim();
    if cleaned.is_empty() {
        exe_name.to_string()
    } else {
        let mut chars = cleaned.chars();
        match chars.next() {
            Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
            None => exe_name.to_string(),
        }
    }
}

fn parse_vdf_kv_value(line: &str, key: &str) -> Option<String> {
    let mut parts = Vec::new();
    let mut in_quotes = false;
    let mut cur = String::new();
    let mut escaped = false;
    for ch in line.chars() {
        if escaped {
            cur.push(ch);
            escaped = false;
            continue;
        }
        if ch == '\\' && in_quotes {
            escaped = true;
            continue;
        }
        if ch == '"' {
            if in_quotes {
                parts.push(std::mem::take(&mut cur));
                in_quotes = false;
            } else {
                in_quotes = true;
            }
        } else if in_quotes {
            cur.push(ch);
        }
    }
    if parts.len() >= 2 && parts[0].eq_ignore_ascii_case(key) {
        Some(parts[1].clone())
    } else {
        None
    }
}

fn find_main_exe_in_dir(dir: &Path, game_name: &str, install_dir: &str) -> Option<PathBuf> {
    const SKIP_DIRS: &[&str] = &[
        "_commonredist",
        "redist",
        "directx",
        "support",
        "easyanticheat",
        "battleye",
        "crashreport",
        "crashreporter",
        "uninstall",
        "tools",
        "sdk",
        "bonus",
        "soundtrack",
        "artbook",
    ];

    let norm_name: String = game_name
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_lowercase();
    let norm_dir: String = install_dir
        .chars()
        .filter(|c| c.is_alphanumeric())
        .collect::<String>()
        .to_lowercase();

    let mut candidates: Vec<(i64, PathBuf)> = Vec::new();
    let mut stack: Vec<(PathBuf, usize)> = vec![(dir.to_path_buf(), 0)];

    while let Some((cur_dir, depth)) = stack.pop() {
        if depth > 3 {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&cur_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if meta.is_dir() {
                let dname = entry.file_name().to_string_lossy().to_lowercase();
                if !SKIP_DIRS.iter().any(|s| dname.contains(s)) && depth < 3 {
                    stack.push((p, depth + 1));
                }
            } else if meta.is_file() {
                let fname = entry.file_name().to_string_lossy().to_lowercase();
                if !fname.ends_with(".exe") || is_excluded_non_game_exe(&fname) {
                    continue;
                }
                let stem_norm: String = Path::new(&fname)
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default()
                    .chars()
                    .filter(|c| c.is_alphanumeric())
                    .collect();
                let mut score: i64 = (meta.len() / (1024 * 1024)).min(350) as i64;
                if fname.ends_with("-win64-shipping.exe") {
                    score += 1100;
                }
                if !stem_norm.is_empty()
                    && (stem_norm == norm_name
                        || stem_norm == norm_dir
                        || (!norm_dir.is_empty()
                            && norm_dir.contains(&stem_norm)
                            && stem_norm.len() >= 4)
                        || (!norm_name.is_empty()
                            && norm_name.contains(&stem_norm)
                            && stem_norm.len() >= 4))
                {
                    score += 900;
                }
                if fname.contains("launcher")
                    || fname.contains("config")
                    || fname.contains("server")
                {
                    score -= 450;
                }
                if depth == 0 {
                    score += 80;
                }
                candidates.push((score, p));
            }
        }
    }

    candidates.sort_by_key(|a| std::cmp::Reverse(a.0));
    candidates.into_iter().next().map(|(_, p)| p)
}

fn discover_steam_games() -> Vec<DiscoveredGame> {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};

    let mut out = Vec::new();
    let steam_root = read_reg_string_root(HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath")
        .or_else(|| {
            read_reg_string_root(
                HKEY_LOCAL_MACHINE,
                r"SOFTWARE\WOW6432Node\Valve\Steam",
                "InstallPath",
            )
        });
    let Some(steam_root) = steam_root else {
        return out;
    };

    let mut libraries: Vec<PathBuf> = vec![PathBuf::from(steam_root.replace('/', "\\"))];
    let vdf_path = libraries[0].join("steamapps").join("libraryfolders.vdf");
    if let Ok(content) = std::fs::read_to_string(&vdf_path) {
        for line in content.lines() {
            if let Some(p) = parse_vdf_kv_value(line, "path") {
                let pb = PathBuf::from(p.replace('/', "\\"));
                if pb.is_dir()
                    && !libraries.iter().any(|l| {
                        l.to_string_lossy()
                            .eq_ignore_ascii_case(&pb.to_string_lossy())
                    })
                {
                    libraries.push(pb);
                }
            }
        }
    }

    const SKIP_STEAM_TITLES: &[&str] = &[
        "steamworks common redistributables",
        "proton",
        "steam linux runtime",
        "wallpaper engine",
        "soundpad",
        "lossless scaling",
        "ovr toolkit",
        "fps monitor",
    ];

    for lib in libraries {
        let steamapps = lib.join("steamapps");
        let Ok(entries) = std::fs::read_dir(&steamapps) else {
            continue;
        };
        for entry in entries.flatten() {
            let fname = entry.file_name().to_string_lossy().to_lowercase();
            if !fname.starts_with("appmanifest_") || !fname.ends_with(".acf") {
                continue;
            }
            let Ok(acf) = std::fs::read_to_string(entry.path()) else {
                continue;
            };
            let mut name = String::new();
            let mut installdir = String::new();
            for line in acf.lines() {
                if name.is_empty() {
                    if let Some(v) = parse_vdf_kv_value(line, "name") {
                        name = v;
                    }
                }
                if installdir.is_empty() {
                    if let Some(v) = parse_vdf_kv_value(line, "installdir") {
                        installdir = v;
                    }
                }
                if !name.is_empty() && !installdir.is_empty() {
                    break;
                }
            }
            if name.is_empty() || installdir.is_empty() {
                continue;
            }
            let low_name = name.to_lowercase();
            if SKIP_STEAM_TITLES.iter().any(|s| low_name.contains(s)) {
                continue;
            }
            let game_dir = steamapps.join("common").join(&installdir);
            if !game_dir.is_dir() {
                continue;
            }
            if let Some(exe_pb) = find_main_exe_in_dir(&game_dir, &name, &installdir) {
                let exe_name = exe_pb
                    .file_name()
                    .map(|s| s.to_string_lossy().to_lowercase())
                    .unwrap_or_default();
                if !exe_name.is_empty() && !is_excluded_non_game_exe(&exe_name) {
                    out.push(DiscoveredGame {
                        title: name,
                        exe_name,
                        exe_path: exe_pb.to_string_lossy().to_string(),
                        source: GameSource::Steam,
                    });
                }
            }
        }
    }

    out
}

fn discover_epic_games() -> Vec<DiscoveredGame> {
    let mut out = Vec::new();
    let manifests_dir = PathBuf::from(r"C:\ProgramData\Epic\EpicGamesLauncher\Data\Manifests");
    let Ok(entries) = std::fs::read_dir(&manifests_dir) else {
        return out;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) != Some("item") {
            continue;
        }
        let Ok(raw) = std::fs::read_to_string(&p) else {
            continue;
        };
        let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
            continue;
        };
        let Some(display) = val.get("DisplayName").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(loc) = val.get("InstallLocation").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(launch) = val.get("LaunchExecutable").and_then(|v| v.as_str()) else {
            continue;
        };
        let exe_pb = PathBuf::from(loc).join(launch.replace('/', "\\"));
        if !exe_pb.is_file() {
            continue;
        }
        let exe_name = exe_pb
            .file_name()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        if exe_name.is_empty() || is_excluded_non_game_exe(&exe_name) {
            continue;
        }
        out.push(DiscoveredGame {
            title: display.trim().to_string(),
            exe_name,
            exe_path: exe_pb.to_string_lossy().to_string(),
            source: GameSource::Epic,
        });
    }
    out
}

/// Discovers games previously launched on this PC (Windows GameConfigStore)
/// plus installed Steam & Epic titles, returning deduplicated entries with real `.exe` paths.
pub fn discover_pc_games() -> Vec<DiscoveredGame> {
    use windows::Win32::System::Registry::HKEY_CURRENT_USER;

    let mut by_exe: HashMap<String, DiscoveredGame> = HashMap::new();

    // Scan Steam & Epic first for official game titles; keep install roots so
    // GameConfigStore's real binary (e.g. *-Win64-Shipping.exe) can replace stubs.
    let mut store_roots: Vec<(String, String, String)> = Vec::new();
    for g in discover_steam_games()
        .into_iter()
        .chain(discover_epic_games())
    {
        let p_norm = g.exe_path.replace('/', "\\");
        let p_low = p_norm.to_lowercase();
        let root_low = if let Some(idx) = p_low.find("\\steamapps\\common\\") {
            let after = &p_low[idx + "\\steamapps\\common\\".len()..];
            let folder = after.split('\\').next().unwrap_or("");
            format!(
                "{}{}",
                &p_low[..idx + "\\steamapps\\common\\".len()],
                folder
            )
        } else {
            Path::new(&p_low)
                .parent()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default()
        };
        if !root_low.is_empty() {
            store_roots.push((root_low, g.exe_name.clone(), g.title.clone()));
        }
        by_exe.entry(g.exe_name.clone()).or_insert(g);
    }

    // Windows GameConfigStore records games previously launched on this PC.
    const GCS_ROOT: &str = r"System\GameConfigStore\Children";
    for child in enum_reg_subkeys(HKEY_CURRENT_USER, GCS_ROOT) {
        let sub = format!(r"{}\{}", GCS_ROOT, child);
        let Some(exe_path) = read_reg_string_root(HKEY_CURRENT_USER, &sub, "MatchedExeFullPath")
        else {
            continue;
        };
        let path_low = exe_path.replace('/', "\\").to_lowercase();
        if is_excluded_non_game_path(&path_low) {
            continue;
        }
        let pb = Path::new(&exe_path);
        if !pb.is_file() {
            continue;
        }
        let Some(exe_name) = pb.file_name().map(|s| s.to_string_lossy().to_lowercase()) else {
            continue;
        };
        if !exe_name.ends_with(".exe") || is_excluded_non_game_exe(&exe_name) {
            continue;
        }
        let raw_title = read_reg_string_root(HKEY_CURRENT_USER, &sub, "TitleName");

        // If already known from Steam/Epic under the exact same exe_name, refresh its path
        if let Some(existing) = by_exe.get_mut(&exe_name) {
            existing.exe_path = exe_path;
            continue;
        }

        // Replace store stub if the launched binary lives inside the same game folder.
        let matched_store = store_roots
            .iter()
            .find(|(root_low, _, _)| path_low.starts_with(root_low.as_str()))
            .cloned();

        if let Some((_, old_exe, official_title)) = matched_store {
            let src = by_exe
                .remove(&old_exe)
                .map(|old| old.source)
                .unwrap_or(GameSource::Recent);
            by_exe.insert(
                exe_name.clone(),
                DiscoveredGame {
                    title: official_title,
                    exe_name,
                    exe_path,
                    source: src,
                },
            );
            continue;
        }

        let title = prettify_game_title(raw_title.as_deref(), &exe_path, &exe_name);

        by_exe.insert(
            exe_name.clone(),
            DiscoveredGame {
                title,
                exe_name,
                exe_path,
                source: GameSource::Recent,
            },
        );
    }

    let mut list: Vec<DiscoveredGame> = by_exe.into_values().collect();
    list.sort_by_key(|a| a.title.to_lowercase());
    list
}

/// Extracts the real Windows `.exe` icon as unmultiplied RGBA8 `(width, height, pixels)`.
#[cfg(windows)]
pub fn extract_exe_icon_rgba(exe_path: &str) -> Option<(u32, u32, Vec<u8>)> {
    use std::ffi::c_void;
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{
        DeleteObject, GetDC, GetDIBits, GetObjectW, ReleaseDC, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    use windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES;
    use windows::Win32::UI::Shell::{SHGetFileInfoW, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON};
    use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO};

    if exe_path.is_empty() || !Path::new(exe_path).is_file() {
        return None;
    }

    let wide = to_wide(exe_path);
    unsafe {
        let mut shfi = SHFILEINFOW::default();
        let ok = SHGetFileInfoW(
            PCWSTR(wide.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(0),
            Some(&mut shfi),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            SHGFI_ICON | SHGFI_LARGEICON,
        );
        if ok == 0 || shfi.hIcon.0 == 0 {
            return None;
        }
        let hicon = shfi.hIcon;

        let mut icon_info = ICONINFO::default();
        if GetIconInfo(hicon, &mut icon_info).is_err() {
            let _ = DestroyIcon(hicon);
            return None;
        }

        let mut result: Option<(u32, u32, Vec<u8>)> = None;

        if !icon_info.hbmColor.is_invalid() {
            let mut bmp = BITMAP::default();
            let got = GetObjectW(
                icon_info.hbmColor,
                std::mem::size_of::<BITMAP>() as i32,
                Some(&mut bmp as *mut BITMAP as *mut c_void),
            );
            if got > 0 && bmp.bmWidth > 0 && bmp.bmHeight > 0 {
                let w = bmp.bmWidth as u32;
                let h = bmp.bmHeight as u32;
                let mut bmi = BITMAPINFO::default();
                bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
                bmi.bmiHeader.biWidth = w as i32;
                bmi.bmiHeader.biHeight = -(h as i32); // top-down
                bmi.bmiHeader.biPlanes = 1;
                bmi.bmiHeader.biBitCount = 32;
                bmi.bmiHeader.biCompression = BI_RGB.0;

                let hdc = GetDC(HWND(0));
                if !hdc.is_invalid() {
                    let mut bgra = vec![0u8; (w * h * 4) as usize];
                    let lines = GetDIBits(
                        hdc,
                        icon_info.hbmColor,
                        0,
                        h,
                        Some(bgra.as_mut_ptr() as *mut c_void),
                        &mut bmi,
                        DIB_RGB_COLORS,
                    );
                    if lines > 0 {
                        let has_alpha = bgra.as_chunks::<4>().0.iter().any(|px| px[3] != 0);
                        let mut mask_buf = Vec::new();
                        let use_mask = if !has_alpha && !icon_info.hbmMask.is_invalid() {
                            mask_buf.resize((w * h * 4) as usize, 0);
                            let mut mask_bmi = bmi;
                            GetDIBits(
                                hdc,
                                icon_info.hbmMask,
                                0,
                                h,
                                Some(mask_buf.as_mut_ptr() as *mut c_void),
                                &mut mask_bmi,
                                DIB_RGB_COLORS,
                            ) > 0
                        } else {
                            false
                        };

                        let mut rgba = vec![0u8; (w * h * 4) as usize];
                        for i in (0..bgra.len()).step_by(4) {
                            let b = bgra[i];
                            let g = bgra[i + 1];
                            let r = bgra[i + 2];
                            let a = if has_alpha {
                                bgra[i + 3]
                            } else if use_mask {
                                if mask_buf[i] > 127 {
                                    0
                                } else {
                                    255
                                }
                            } else {
                                255
                            };
                            rgba[i] = r;
                            rgba[i + 1] = g;
                            rgba[i + 2] = b;
                            rgba[i + 3] = a;
                        }
                        result = Some((w, h, rgba));
                    }
                    let _ = ReleaseDC(HWND(0), hdc);
                }
            }
        }

        if !icon_info.hbmColor.is_invalid() {
            let _ = DeleteObject(icon_info.hbmColor);
        }
        if !icon_info.hbmMask.is_invalid() {
            let _ = DeleteObject(icon_info.hbmMask);
        }
        let _ = DestroyIcon(hicon);
        result
    }
}

/// Returns PIDs of currently visible top-level windows that occupy an entire monitor
/// (exclusive fullscreen or borderless fullscreen), excluding shell/desktop/cloaked windows.
#[cfg(windows)]
pub fn get_fullscreen_window_pids() -> HashSet<u32> {
    use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT};
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClassNameW, GetDesktopWindow, GetShellWindow, GetWindowLongW,
        GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible, GWL_EXSTYLE, GWL_STYLE,
        WS_CAPTION, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
    };

    struct Ctx {
        shell: HWND,
        desktop: HWND,
        self_pid: u32,
        pids: HashSet<u32>,
    }

    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = &mut *(lparam.0 as *mut Ctx);
        if hwnd == ctx.shell || hwnd == ctx.desktop {
            return BOOL(1);
        }
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return BOOL(1);
        }

        // Skip cloaked UWP/virtual-desktop background windows
        let mut cloaked: u32 = 0;
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut _,
            std::mem::size_of::<u32>() as u32,
        );
        if cloaked != 0 {
            return BOOL(1);
        }

        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if (ex_style & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0)) != 0 {
            return BOOL(1);
        }

        let mut cls_buf = [0u16; 128];
        let cls_len = GetClassNameW(hwnd, &mut cls_buf);
        if cls_len > 0 {
            let cls = String::from_utf16_lossy(&cls_buf[..cls_len as usize]);
            if matches!(
                cls.as_str(),
                "Progman"
                    | "WorkerW"
                    | "Shell_TrayWnd"
                    | "Shell_SecondaryTrayWnd"
                    | "Windows.UI.Core.CoreWindow"
                    | "ApplicationFrameWindow"
            ) {
                return BOOL(1);
            }
        }

        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_err() {
            return BOOL(1);
        }
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        if w < 640 || h < 400 {
            return BOOL(1);
        }

        let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(hmon, &mut mi).as_bool() {
            return BOOL(1);
        }
        let mon = mi.rcMonitor;

        // Window must cover the full monitor (including taskbar area) AND not be a standard titled window
        let covers_monitor = rect.left <= mon.left + 2
            && rect.top <= mon.top + 2
            && rect.right >= mon.right - 2
            && rect.bottom >= mon.bottom - 2;
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let has_caption = (style & WS_CAPTION.0) == WS_CAPTION.0;

        if covers_monitor && !has_caption {
            let mut pid: u32 = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid > 4 && pid != ctx.self_pid {
                ctx.pids.insert(pid);
            }
        }

        BOOL(1)
    }

    unsafe {
        let mut ctx = Ctx {
            shell: GetShellWindow(),
            desktop: GetDesktopWindow(),
            self_pid: std::process::id(),
            pids: HashSet::new(),
        };
        let _ = EnumWindows(Some(enum_cb), LPARAM(&mut ctx as *mut Ctx as isize));
        ctx.pids
    }
}
