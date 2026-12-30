mod games;
mod sensors;

pub use games::{
    discover_pc_games, extract_exe_icon_rgba, get_fullscreen_window_pids, is_excluded_non_game_exe,
    DiscoveredGame, GameSource,
};
pub use sensors::{
    query_active_nics, query_cpu_ctx_irq, query_cpu_freq, query_disk_io, query_shared_mem_sensors,
    NvmlClient, WmiHwmClient,
};

use crate::config::Theme;
use std::collections::BTreeMap;
use std::net::{SocketAddr, TcpStream};
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::time::{Duration, Instant};
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Debug, Clone, Default)]
pub struct DiskIoTotals {
    pub read_bytes: u64,
    pub write_bytes: u64,
    pub read_count: u64,
    pub write_count: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiskHealth {
    Healthy,
    Warning,
    Unhealthy,
    Unknown,
}

#[derive(Debug, Clone)]
pub struct PhysicalDiskInfo {
    pub name: String,
    pub media_label: String,
    pub health: DiskHealth,
    pub size_bytes: u64,
    pub temp_c: Option<f64>,
    pub wear_pct: Option<u32>,
}

#[derive(Debug, Clone, Default)]
pub struct GpuDeviceMetrics {
    pub name: String,
    pub temp_c: Option<f64>,
    pub util_pct: Option<f64>,
    pub vram_used: u64,
    pub vram_total: u64,
    pub fan_pct: Option<f64>,
    pub power_w: Option<f64>,
}

#[derive(Debug, Clone, Default)]
pub struct GpuSensors {
    pub devices: Vec<GpuDeviceMetrics>,
}

#[derive(Debug, Clone, Default)]
pub struct HwmSensors {
    pub temps: BTreeMap<String, f64>,
    pub fans: BTreeMap<String, f64>,
    pub power: BTreeMap<String, f64>,
}

#[derive(Debug, Clone, Default)]
pub struct BatteryStatus {
    pub percent: f32,
    pub charging: bool,
}

#[derive(Debug, Clone, Default)]
pub struct CpuFreqInfo {
    pub current_mhz: f64,
    pub max_mhz: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PowerPlan {
    PowerSaver,
    #[default]
    Balanced,
    HighPerformance,
    Custom,
}

#[cfg(windows)]
pub fn enable_dark_titlebar(hwnd_raw: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};

    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw);
    let enabled: u32 = 1;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &enabled as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
    }
}

#[cfg(windows)]
pub fn apply_window_hicon(hwnd_raw: isize, theme: Theme) {
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        DestroyIcon, SendMessageW, HICON, ICON_BIG, ICON_SMALL, WM_SETICON,
    };

    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw);
    if let Some(big) = crate::icon::create_win32_hicon(theme, 64) {
        unsafe {
            let prev = SendMessageW(hwnd, WM_SETICON, WPARAM(ICON_BIG as usize), LPARAM(big.0));
            if prev.0 != 0 {
                let _ = DestroyIcon(HICON(prev.0));
            }
        }
    }
    if let Some(small) = crate::icon::create_win32_hicon(theme, 32) {
        unsafe {
            let prev = SendMessageW(
                hwnd,
                WM_SETICON,
                WPARAM(ICON_SMALL as usize),
                LPARAM(small.0),
            );
            if prev.0 != 0 {
                let _ = DestroyIcon(HICON(prev.0));
            }
        }
    }
}

#[cfg(windows)]
pub fn show_and_focus_window(hwnd_raw: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
    };

    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw);
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOW);
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
    }
}

#[cfg(windows)]
pub fn hide_window(hwnd_raw: isize) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_HIDE};

    if hwnd_raw == 0 {
        return;
    }
    let hwnd = HWND(hwnd_raw);
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

pub fn flush_dns_cache() -> bool {
    Command::new("ipconfig")
        .arg("/flushdns")
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const AETHER_RUN_NAME: &str = "Aether";

#[cfg(windows)]
pub(super) fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
pub(super) fn read_reg_string_root(
    root: windows::Win32::System::Registry::HKEY,
    subkey: &str,
    value_name: &str,
) -> Option<String> {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, KEY_READ, REG_EXPAND_SZ, REG_MULTI_SZ,
        REG_SZ, REG_VALUE_TYPE,
    };

    let subkey_w = to_wide(subkey);
    let val_w = to_wide(value_name);

    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(root, PCWSTR(subkey_w.as_ptr()), 0, KEY_READ, &mut hkey).is_err() {
            return None;
        }
        let mut data_type = REG_VALUE_TYPE(0);
        let mut byte_len: u32 = 0;
        if RegQueryValueExW(
            hkey,
            PCWSTR(val_w.as_ptr()),
            None,
            Some(&mut data_type),
            None,
            Some(&mut byte_len),
        )
        .is_err()
            || byte_len == 0
        {
            let _ = RegCloseKey(hkey);
            return None;
        }
        let mut buf = vec![0u8; byte_len as usize];
        let res = RegQueryValueExW(
            hkey,
            PCWSTR(val_w.as_ptr()),
            None,
            Some(&mut data_type),
            Some(buf.as_mut_ptr()),
            Some(&mut byte_len),
        );
        let _ = RegCloseKey(hkey);
        if res.is_err() {
            return None;
        }
        if data_type == REG_SZ || data_type == REG_EXPAND_SZ || data_type == REG_MULTI_SZ {
            let u16_slice =
                std::slice::from_raw_parts(buf.as_ptr() as *const u16, (byte_len as usize) / 2);
            let end = u16_slice
                .iter()
                .position(|&c| c == 0)
                .unwrap_or(u16_slice.len());
            let s = String::from_utf16_lossy(&u16_slice[..end])
                .trim()
                .to_string();
            if !s.is_empty() {
                return Some(s);
            }
        }
        None
    }
}

#[cfg(windows)]
fn write_hkcu_string(subkey: &str, name: &str, value: &str) -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_WRITE,
        REG_OPTION_NON_VOLATILE, REG_SZ,
    };

    let subkey_w = to_wide(subkey);
    let name_w = to_wide(name);
    let val_w = to_wide(value);
    let bytes = unsafe { std::slice::from_raw_parts(val_w.as_ptr() as *const u8, val_w.len() * 2) };

    unsafe {
        let mut hkey = HKEY::default();
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey_w.as_ptr()),
            0,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut hkey,
            None,
        )
        .is_err()
        {
            return false;
        }
        let ok = RegSetValueExW(hkey, PCWSTR(name_w.as_ptr()), 0, REG_SZ, Some(bytes)).is_ok();
        let _ = RegCloseKey(hkey);
        ok
    }
}

#[cfg(windows)]
fn delete_hkcu_value(subkey: &str, name: &str) -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegDeleteValueW, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER, KEY_WRITE,
    };

    let subkey_w = to_wide(subkey);
    let name_w = to_wide(name);

    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey_w.as_ptr()),
            0,
            KEY_WRITE,
            &mut hkey,
        )
        .is_err()
        {
            return false;
        }
        let ok = RegDeleteValueW(hkey, PCWSTR(name_w.as_ptr())).is_ok();
        let _ = RegCloseKey(hkey);
        ok
    }
}

#[cfg(windows)]
pub(super) fn enum_reg_subkeys(
    root: windows::Win32::System::Registry::HKEY,
    subkey: &str,
) -> Vec<String> {
    use windows::core::{PCWSTR, PWSTR};
    use windows::Win32::Foundation::ERROR_NO_MORE_ITEMS;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegEnumKeyExW, RegOpenKeyExW, HKEY, KEY_READ,
    };

    let mut out = Vec::new();
    let subkey_w = to_wide(subkey);

    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(root, PCWSTR(subkey_w.as_ptr()), 0, KEY_READ, &mut hkey).is_err() {
            return out;
        }
        let mut idx: u32 = 0;
        loop {
            let mut name_buf = [0u16; 260];
            let mut name_len = name_buf.len() as u32;
            let err = RegEnumKeyExW(
                hkey,
                idx,
                PWSTR(name_buf.as_mut_ptr()),
                &mut name_len,
                None,
                PWSTR::null(),
                None,
                None,
            );
            if err == ERROR_NO_MORE_ITEMS {
                break;
            }
            idx += 1;
            if err.is_err() {
                continue;
            }
            let name = String::from_utf16_lossy(&name_buf[..name_len as usize])
                .trim()
                .to_string();
            if !name.is_empty() {
                out.push(name);
            }
        }
        let _ = RegCloseKey(hkey);
    }
    out
}

pub fn is_aether_autostart_enabled() -> bool {
    use windows::Win32::System::Registry::HKEY_CURRENT_USER;
    read_reg_string_root(HKEY_CURRENT_USER, RUN_SUBKEY, AETHER_RUN_NAME).is_some()
}

pub fn set_aether_autostart(enabled: bool, start_in_tray: bool) -> bool {
    if !enabled {
        return delete_hkcu_value(RUN_SUBKEY, AETHER_RUN_NAME);
    }
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let cmd = if start_in_tray {
        format!("\"{}\" --tray", exe.display())
    } else {
        format!("\"{}\"", exe.display())
    };
    write_hkcu_string(RUN_SUBKEY, AETHER_RUN_NAME, &cmd)
}

const GUID_POWER_SAVER: windows::core::GUID =
    windows::core::GUID::from_u128(0xa1841308_3541_4fab_bc81_f71556f20b4a);
const GUID_BALANCED: windows::core::GUID =
    windows::core::GUID::from_u128(0x381b4222_f694_41f0_9685_ff5bb260df2e);
const GUID_HIGH_PERF: windows::core::GUID =
    windows::core::GUID::from_u128(0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c);
const GUID_ULTIMATE_PERF: windows::core::GUID =
    windows::core::GUID::from_u128(0xe9a42b02_d5df_448d_aa00_03f14749eb61);

pub fn get_active_power_plan() -> PowerPlan {
    use windows::Win32::Foundation::{LocalFree, HLOCAL};
    use windows::Win32::System::Power::PowerGetActiveScheme;

    unsafe {
        let mut ptr: *mut windows::core::GUID = std::ptr::null_mut();
        if PowerGetActiveScheme(None, &mut ptr).0 == 0 && !ptr.is_null() {
            let guid = *ptr;
            let _ = LocalFree(HLOCAL(ptr as *mut _));
            if guid == GUID_POWER_SAVER {
                return PowerPlan::PowerSaver;
            }
            if guid == GUID_BALANCED {
                return PowerPlan::Balanced;
            }
            if guid == GUID_HIGH_PERF || guid == GUID_ULTIMATE_PERF {
                return PowerPlan::HighPerformance;
            }
            return PowerPlan::Custom;
        }
    }
    PowerPlan::Balanced
}

pub fn set_power_plan(plan: PowerPlan) -> bool {
    use windows::Win32::System::Power::PowerSetActiveScheme;

    let guid = match plan {
        PowerPlan::PowerSaver => &GUID_POWER_SAVER,
        PowerPlan::Balanced => &GUID_BALANCED,
        PowerPlan::HighPerformance => &GUID_HIGH_PERF,
        PowerPlan::Custom => return false,
    };
    unsafe { PowerSetActiveScheme(None, Some(guid as *const _)).0 == 0 }
}

pub fn terminate_process_by_pid(pid: u32) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, TerminateProcess, PROCESS_TERMINATE};

    if pid <= 4 || pid == std::process::id() {
        return false;
    }
    unsafe {
        if let Ok(handle) = OpenProcess(PROCESS_TERMINATE, false, pid) {
            let ok = TerminateProcess(handle, 1).is_ok();
            let _ = CloseHandle(handle);
            return ok;
        }
    }
    false
}

pub fn reveal_file_in_explorer(path: &str) {
    if path.is_empty() {
        return;
    }
    let arg = format!("/select,\"{}\"", path);
    let _ = Command::new("explorer.exe").raw_arg(arg).spawn();
}

pub fn open_folder_in_explorer(path: &str) {
    if path.is_empty() {
        return;
    }
    let _ = Command::new("explorer.exe").arg(path).spawn();
}

pub fn measure_tcp_ping_ms() -> Option<f64> {
    let targets: [SocketAddr; 2] = [([1, 1, 1, 1], 443).into(), ([8, 8, 8, 8], 443).into()];
    let timeout = Duration::from_millis(1200);
    for addr in targets {
        let t0 = Instant::now();
        if TcpStream::connect_timeout(&addr, timeout).is_ok() {
            return Some(t0.elapsed().as_secs_f64() * 1000.0);
        }
    }
    None
}

#[cfg(windows)]
fn read_reg_string(subkey: &str, value_name: &str) -> Option<String> {
    use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
    read_reg_string_root(HKEY_LOCAL_MACHINE, subkey, value_name)
}

pub fn read_cpu_name() -> String {
    read_reg_string(
        r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
        "ProcessorNameString",
    )
    .unwrap_or_default()
}

pub fn read_mobo_and_bios() -> (String, String) {
    let key = r"HARDWARE\DESCRIPTION\System\BIOS";
    let manuf = read_reg_string(key, "BaseBoardManufacturer").unwrap_or_default();
    let prod = read_reg_string(key, "BaseBoardProduct").unwrap_or_default();
    let mobo = format!("{} {}", manuf, prod).trim().to_string();

    let bios_v = read_reg_string(key, "BIOSVersion").unwrap_or_default();
    let bios_d = read_reg_string(key, "BIOSReleaseDate").unwrap_or_default();
    let bios = if !bios_v.is_empty() {
        if !bios_d.is_empty() {
            format!("{} ({})", bios_v, bios_d)
        } else {
            bios_v
        }
    } else {
        String::new()
    };

    (mobo, bios)
}

pub fn read_registry_gpu() -> Option<String> {
    for idx in 0..4 {
        let sub = format!(
            r"SYSTEM\CurrentControlSet\Control\Class\{{4d36e968-e325-11ce-bfc1-08002be10318}}\{:04}",
            idx
        );
        if let Some(desc) = read_reg_string(&sub, "DriverDesc") {
            let lower = desc.to_lowercase();
            if !lower.contains("basic display")
                && !lower.contains("parsec")
                && !lower.contains("virtual")
            {
                return Some(desc);
            }
        }
    }
    read_reg_string(
        r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}\0000",
        "DriverDesc",
    )
}

pub fn read_windows_os_version() -> String {
    let key = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let product = read_reg_string(key, "ProductName").unwrap_or_else(|| "Windows".to_string());
    let build = read_reg_string(key, "CurrentBuildNumber").unwrap_or_default();
    let display = read_reg_string(key, "DisplayVersion").unwrap_or_default();

    let build_num: u32 = build.parse().unwrap_or(0);
    let fixed_product = if build_num >= 22000 && product.contains("Windows 10") {
        product.replace("Windows 10", "Windows 11")
    } else {
        product
    };

    match (display.is_empty(), build.is_empty()) {
        (false, false) => format!("{} {} (Build {})", fixed_product, display, build),
        (true, false) => format!("{} (Build {})", fixed_product, build),
        _ => fixed_product,
    }
}

fn available_physical_ram() -> u64 {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    unsafe {
        let mut status = MEMORYSTATUSEX {
            dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
            ..Default::default()
        };
        if GlobalMemoryStatusEx(&mut status).is_ok() {
            status.ullAvailPhys
        } else {
            0
        }
    }
}

pub fn empty_all_working_sets() -> u64 {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::ProcessStatus::{K32EmptyWorkingSet, K32EnumProcesses};
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
    };

    let before = available_physical_ram();
    let mut pids = vec![0u32; 4096];
    let mut bytes_returned = 0u32;

    unsafe {
        if K32EnumProcesses(
            pids.as_mut_ptr(),
            (pids.len() * std::mem::size_of::<u32>()) as u32,
            &mut bytes_returned,
        )
        .as_bool()
        {
            let count = (bytes_returned as usize) / std::mem::size_of::<u32>();
            for &pid in pids.iter().take(count) {
                if pid <= 4 {
                    continue;
                }
                if let Ok(handle) = OpenProcess(
                    PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_QUOTA,
                    false,
                    pid,
                ) {
                    let _ = K32EmptyWorkingSet(handle);
                    let _ = CloseHandle(handle);
                }
            }
        }
    }

    let after = available_physical_ram();
    after.saturating_sub(before)
}

pub fn query_recycle_bin_size() -> u64 {
    use windows::Win32::UI::Shell::{SHQueryRecycleBinW, SHQUERYRBINFO};
    unsafe {
        let mut info = SHQUERYRBINFO {
            cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32,
            ..Default::default()
        };
        if SHQueryRecycleBinW(None, &mut info).is_ok() && info.i64Size > 0 {
            info.i64Size as u64
        } else {
            0
        }
    }
}

pub fn empty_recycle_bin() -> u64 {
    use windows::Win32::UI::Shell::{
        SHEmptyRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND,
    };
    let sz = query_recycle_bin_size();
    unsafe {
        let _ = SHEmptyRecycleBinW(
            None,
            None,
            SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND,
        );
    }
    sz
}

pub fn query_battery() -> Option<BatteryStatus> {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    unsafe {
        let mut st = SYSTEM_POWER_STATUS::default();
        if GetSystemPowerStatus(&mut st).is_ok() {
            if st.BatteryFlag == 128 || st.BatteryLifePercent == 255 {
                return None;
            }
            return Some(BatteryStatus {
                percent: st.BatteryLifePercent as f32,
                charging: st.ACLineStatus == 1,
            });
        }
    }
    None
}

pub fn query_screen_resolution() -> (i32, i32) {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) }
}

pub fn system_uptime_secs() -> u64 {
    use windows::Win32::System::SystemInformation::GetTickCount64;
    unsafe { GetTickCount64() / 1000 }
}
