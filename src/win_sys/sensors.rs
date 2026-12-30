use super::{
    to_wide, CpuFreqInfo, DiskHealth, DiskIoTotals, GpuDeviceMetrics, GpuSensors, HwmSensors,
    PhysicalDiskInfo,
};
use std::collections::{BTreeMap, HashMap};
use std::ffi::{c_char, c_int, c_uint, CStr};
use std::os::windows::process::CommandExt;
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ProcessorPowerInformation {
    number: u32,
    max_mhz: u32,
    current_mhz: u32,
    mhz_limit: u32,
    max_idle_state: u32,
    current_idle_state: u32,
}

pub fn query_cpu_freq(logical_cores: usize) -> Option<CpuFreqInfo> {
    use windows::Win32::System::Power::{CallNtPowerInformation, ProcessorInformation};

    let n = logical_cores.max(1);
    let mut info = vec![ProcessorPowerInformation::default(); n];
    let byte_len = (n * std::mem::size_of::<ProcessorPowerInformation>()) as u32;

    let status = unsafe {
        CallNtPowerInformation(
            ProcessorInformation,
            None,
            0,
            Some(info.as_mut_ptr() as *mut _),
            byte_len,
        )
    };

    if status.0 == 0 {
        let mut sum_cur = 0.0;
        let mut max_m = 0u32;
        let mut count = 0usize;
        for p in &info {
            if p.current_mhz > 0 {
                sum_cur += p.current_mhz as f64;
                count += 1;
            }
            if p.max_mhz > max_m {
                max_m = p.max_mhz;
            }
        }
        if count > 0 {
            return Some(CpuFreqInfo {
                current_mhz: sum_cur / count as f64,
                max_mhz: max_m as f64,
            });
        }
    }
    None
}

pub fn query_cpu_ctx_irq(logical_cores: usize) -> Option<(u64, u64)> {
    use ntapi::ntexapi::{
        NtQuerySystemInformation, SystemPerformanceInformation,
        SystemProcessorPerformanceInformation, SYSTEM_PERFORMANCE_INFORMATION,
        SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION,
    };

    unsafe {
        let mut perf: SYSTEM_PERFORMANCE_INFORMATION = std::mem::zeroed();
        let mut ret_len: u32 = 0;
        let st1 = NtQuerySystemInformation(
            SystemPerformanceInformation,
            &mut perf as *mut _ as *mut _,
            std::mem::size_of::<SYSTEM_PERFORMANCE_INFORMATION>() as u32,
            &mut ret_len,
        );
        if st1 < 0 {
            return None;
        }
        let ctx_switches = perf.ContextSwitches as u64;

        let n = logical_cores.max(1);
        let mut proc_perf: Vec<SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION> =
            vec![std::mem::zeroed(); n];
        let mut ret_len2: u32 = 0;
        let st2 = NtQuerySystemInformation(
            SystemProcessorPerformanceInformation,
            proc_perf.as_mut_ptr() as *mut _,
            (n * std::mem::size_of::<SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION>()) as u32,
            &mut ret_len2,
        );
        let mut interrupts: u64 = 0;
        if st2 >= 0 {
            let count = (ret_len2 as usize)
                / std::mem::size_of::<SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION>();
            for item in proc_perf.iter().take(count.min(n)) {
                interrupts = interrupts.wrapping_add(item.InterruptCount as u64);
            }
        }

        Some((ctx_switches, interrupts))
    }
}

// Disk I/O Counters via IOCTL_DISK_PERFORMANCE

pub fn query_disk_io() -> Option<DiskIoTotals> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows::Win32::System::Ioctl::{DISK_PERFORMANCE, IOCTL_DISK_PERFORMANCE};
    use windows::Win32::System::IO::DeviceIoControl;

    let mut totals = DiskIoTotals::default();
    let mut found_any = false;

    for drive_idx in 0..16 {
        let path_w = to_wide(&format!(r"\\.\PhysicalDrive{}", drive_idx));

        unsafe {
            let handle = match CreateFileW(
                PCWSTR(path_w.as_ptr()),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                None,
            ) {
                Ok(h) if h != INVALID_HANDLE_VALUE => h,
                _ => continue,
            };

            let mut perf = DISK_PERFORMANCE::default();
            let mut bytes_returned: u32 = 0;
            let ok = DeviceIoControl(
                handle,
                IOCTL_DISK_PERFORMANCE,
                None,
                0,
                Some(&mut perf as *mut _ as *mut _),
                std::mem::size_of::<DISK_PERFORMANCE>() as u32,
                Some(&mut bytes_returned),
                None,
            );
            let _ = CloseHandle(handle);

            if ok.is_ok() {
                found_any = true;
                totals.read_bytes = totals
                    .read_bytes
                    .saturating_add(perf.BytesRead.max(0) as u64);
                totals.write_bytes = totals
                    .write_bytes
                    .saturating_add(perf.BytesWritten.max(0) as u64);
                totals.read_count = totals.read_count.saturating_add(perf.ReadCount as u64);
                totals.write_count = totals.write_count.saturating_add(perf.WriteCount as u64);
            }
        }
    }

    if found_any {
        Some(totals)
    } else {
        None
    }
}

// Active Network Interfaces (IPv4 + Link Speed)

pub fn query_active_nics() -> BTreeMap<String, (String, u64)> {
    use windows::Win32::Foundation::ERROR_BUFFER_OVERFLOW;
    use windows::Win32::NetworkManagement::IpHelper::{
        GetAdaptersAddresses, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER,
        GAA_FLAG_SKIP_MULTICAST, IP_ADAPTER_ADDRESSES_LH,
    };
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    use windows::Win32::Networking::WinSock::{AF_INET, SOCKADDR_IN};

    let mut result = BTreeMap::new();
    let flags = GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut buf_len: u32 = 16384;
    let mut buf = vec![0u8; buf_len as usize];

    unsafe {
        let mut ret = GetAdaptersAddresses(
            AF_INET.0 as u32,
            flags,
            None,
            Some(buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH),
            &mut buf_len,
        );
        if ret == ERROR_BUFFER_OVERFLOW.0 {
            buf.resize(buf_len as usize, 0);
            ret = GetAdaptersAddresses(
                AF_INET.0 as u32,
                flags,
                None,
                Some(buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH),
                &mut buf_len,
            );
        }
        if ret != 0 {
            return result;
        }

        let mut ptr = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
        while !ptr.is_null() {
            let adapter = &*ptr;
            if adapter.OperStatus == IfOperStatusUp {
                let name = if !adapter.FriendlyName.0.is_null() {
                    adapter.FriendlyName.to_string().unwrap_or_default()
                } else {
                    String::new()
                };

                let mut unicast = adapter.FirstUnicastAddress;
                while !unicast.is_null() {
                    let ua = &*unicast;
                    let sa = ua.Address.lpSockaddr;
                    if !sa.is_null() && (*sa).sa_family == AF_INET {
                        let sin = &*(sa as *const SOCKADDR_IN);
                        let bytes = sin.sin_addr.S_un.S_addr.to_ne_bytes();
                        let ip = format!("{}.{}.{}.{}", bytes[0], bytes[1], bytes[2], bytes[3]);
                        if !ip.starts_with("127.") && !name.is_empty() {
                            let speed_mbps = adapter.TransmitLinkSpeed / 1_000_000;
                            result.insert(name.clone(), (ip, speed_mbps));
                            break;
                        }
                    }
                    unicast = ua.Next;
                }
            }
            ptr = adapter.Next;
        }
    }

    result
}

// NVIDIA NVML Dynamic Loader (GPU Load %, VRAM, Temp, Fan, Power)

#[repr(C)]
#[derive(Default)]
struct NvmlMemory {
    total: u64,
    free: u64,
    used: u64,
}

#[repr(C)]
#[derive(Default)]
struct NvmlUtilization {
    gpu: c_uint,
    memory: c_uint,
}

type NvmlDevice = *mut core::ffi::c_void;
type FnInit = unsafe extern "C" fn() -> c_int;
type FnShutdown = unsafe extern "C" fn() -> c_int;
type FnGetCount = unsafe extern "C" fn(*mut c_uint) -> c_int;
type FnGetHandle = unsafe extern "C" fn(c_uint, *mut NvmlDevice) -> c_int;
type FnGetName = unsafe extern "C" fn(NvmlDevice, *mut c_char, c_uint) -> c_int;
type FnGetTemp = unsafe extern "C" fn(NvmlDevice, c_uint, *mut c_uint) -> c_int;
type FnGetFan = unsafe extern "C" fn(NvmlDevice, *mut c_uint) -> c_int;
type FnGetPower = unsafe extern "C" fn(NvmlDevice, *mut c_uint) -> c_int;
type FnGetMem = unsafe extern "C" fn(NvmlDevice, *mut NvmlMemory) -> c_int;
type FnGetUtil = unsafe extern "C" fn(NvmlDevice, *mut NvmlUtilization) -> c_int;

pub struct NvmlClient {
    _lib: Option<libloading::Library>,
    fn_shutdown: Option<FnShutdown>,
    fn_get_count: Option<FnGetCount>,
    fn_get_handle: Option<FnGetHandle>,
    fn_get_name: Option<FnGetName>,
    fn_get_temp: Option<FnGetTemp>,
    fn_get_fan: Option<FnGetFan>,
    fn_get_power: Option<FnGetPower>,
    fn_get_mem: Option<FnGetMem>,
    fn_get_util: Option<FnGetUtil>,
    smi_available: bool,
}

impl NvmlClient {
    pub fn new() -> Self {
        let candidates = [
            "nvml.dll",
            r"C:\Windows\System32\nvml.dll",
            r"C:\Program Files\NVIDIA Corporation\NVSMI\nvml.dll",
        ];

        for path in candidates {
            if let Ok(lib) = unsafe { libloading::Library::new(path) } {
                let init_ok = unsafe {
                    lib.get::<FnInit>(b"nvmlInit_v2\0")
                        .or_else(|_| lib.get::<FnInit>(b"nvmlInit\0"))
                        .ok()
                        .map(|f| f() == 0)
                        .unwrap_or(false)
                };
                if init_ok {
                    let fn_shutdown =
                        unsafe { lib.get::<FnShutdown>(b"nvmlShutdown\0").ok().map(|f| *f) };
                    let fn_get_count = unsafe {
                        lib.get::<FnGetCount>(b"nvmlDeviceGetCount_v2\0")
                            .or_else(|_| lib.get::<FnGetCount>(b"nvmlDeviceGetCount\0"))
                            .ok()
                            .map(|f| *f)
                    };
                    let fn_get_handle = unsafe {
                        lib.get::<FnGetHandle>(b"nvmlDeviceGetHandleByIndex_v2\0")
                            .or_else(|_| lib.get::<FnGetHandle>(b"nvmlDeviceGetHandleByIndex\0"))
                            .ok()
                            .map(|f| *f)
                    };
                    let fn_get_name = unsafe {
                        lib.get::<FnGetName>(b"nvmlDeviceGetName\0")
                            .ok()
                            .map(|f| *f)
                    };
                    let fn_get_temp = unsafe {
                        lib.get::<FnGetTemp>(b"nvmlDeviceGetTemperature\0")
                            .ok()
                            .map(|f| *f)
                    };
                    let fn_get_fan = unsafe {
                        lib.get::<FnGetFan>(b"nvmlDeviceGetFanSpeed\0")
                            .ok()
                            .map(|f| *f)
                    };
                    let fn_get_power = unsafe {
                        lib.get::<FnGetPower>(b"nvmlDeviceGetPowerUsage\0")
                            .ok()
                            .map(|f| *f)
                    };
                    let fn_get_mem = unsafe {
                        lib.get::<FnGetMem>(b"nvmlDeviceGetMemoryInfo\0")
                            .ok()
                            .map(|f| *f)
                    };
                    let fn_get_util = unsafe {
                        lib.get::<FnGetUtil>(b"nvmlDeviceGetUtilizationRates\0")
                            .ok()
                            .map(|f| *f)
                    };

                    if fn_get_count.is_some() && fn_get_handle.is_some() && fn_get_name.is_some() {
                        return Self {
                            _lib: Some(lib),
                            fn_shutdown,
                            fn_get_count,
                            fn_get_handle,
                            fn_get_name,
                            fn_get_temp,
                            fn_get_fan,
                            fn_get_power,
                            fn_get_mem,
                            fn_get_util,
                            smi_available: false,
                        };
                    }
                }
            }
        }

        let smi_ok = Command::new("nvidia-smi")
            .args(["--query-gpu=name", "--format=csv,noheader"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false);

        Self {
            _lib: None,
            fn_shutdown: None,
            fn_get_count: None,
            fn_get_handle: None,
            fn_get_name: None,
            fn_get_temp: None,
            fn_get_fan: None,
            fn_get_power: None,
            fn_get_mem: None,
            fn_get_util: None,
            smi_available: smi_ok,
        }
    }

    pub fn query(&self) -> GpuSensors {
        let mut out = GpuSensors::default();

        if let (Some(get_count), Some(get_handle), Some(get_name)) =
            (self.fn_get_count, self.fn_get_handle, self.fn_get_name)
        {
            unsafe {
                let mut count: c_uint = 0;
                if get_count(&mut count) == 0 && count > 0 {
                    for i in 0..count {
                        let mut handle: NvmlDevice = std::ptr::null_mut();
                        if get_handle(i, &mut handle) != 0 {
                            continue;
                        }
                        let mut name_buf = [0 as c_char; 96];
                        let name = if get_name(handle, name_buf.as_mut_ptr(), 96) == 0 {
                            CStr::from_ptr(name_buf.as_ptr())
                                .to_string_lossy()
                                .trim()
                                .to_string()
                        } else {
                            format!("NVIDIA GPU {}", i)
                        };

                        let mut dev = GpuDeviceMetrics {
                            name: name.clone(),
                            ..Default::default()
                        };

                        if let Some(get_mem) = self.fn_get_mem {
                            let mut mem = NvmlMemory::default();
                            if get_mem(handle, &mut mem) == 0 && mem.total > 0 {
                                dev.vram_used = mem.used;
                                dev.vram_total = mem.total;
                            }
                        }

                        if let Some(get_temp) = self.fn_get_temp {
                            let mut t: c_uint = 0;
                            if get_temp(handle, 0, &mut t) == 0 {
                                dev.temp_c = Some(t as f64);
                            }
                        }
                        if let Some(get_util) = self.fn_get_util {
                            let mut u = NvmlUtilization::default();
                            if get_util(handle, &mut u) == 0 {
                                dev.util_pct = Some(u.gpu as f64);
                            }
                        }
                        if let Some(get_fan) = self.fn_get_fan {
                            let mut fan: c_uint = 0;
                            if get_fan(handle, &mut fan) == 0 {
                                dev.fan_pct = Some(fan as f64);
                            }
                        }
                        if let Some(get_power) = self.fn_get_power {
                            let mut mw: c_uint = 0;
                            if get_power(handle, &mut mw) == 0 {
                                dev.power_w = Some(mw as f64 / 1000.0);
                            }
                        }

                        out.devices.push(dev);
                    }
                    return out;
                }
            }
        }

        if self.smi_available {
            if let Ok(output) = Command::new("nvidia-smi")
                .args([
                    "--query-gpu=name,temperature.gpu,utilization.gpu,memory.used,memory.total,fan.speed,power.draw",
                    "--format=csv,noheader,nounits",
                ])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
            {
                if output.status.success() {
                    let s = String::from_utf8_lossy(&output.stdout);
                    if let Some(line) = s.lines().next() {
                        let p: Vec<&str> = line.split(',').map(|x| x.trim()).collect();
                        if p.len() >= 5 {
                            let name = p[0].to_string();
                            let vram_used = p[3].parse::<u64>().unwrap_or(0) * 1024 * 1024;
                            let vram_total = p[4].parse::<u64>().unwrap_or(0) * 1024 * 1024;
                            out.devices.push(GpuDeviceMetrics {
                                name,
                                temp_c: p[1].parse::<f64>().ok(),
                                util_pct: p[2].parse::<f64>().ok(),
                                vram_used,
                                vram_total,
                                fan_pct: p.get(5).and_then(|v| v.parse::<f64>().ok()),
                                power_w: p.get(6).and_then(|v| v.parse::<f64>().ok()),
                            });
                        }
                    }
                }
            }
        }

        out
    }
}

impl Drop for NvmlClient {
    fn drop(&mut self) {
        if let Some(shutdown) = self.fn_shutdown {
            unsafe {
                let _ = shutdown();
            }
        }
    }
}

#[cfg(windows)]
fn variant_to_string(v: &windows::core::VARIANT) -> Option<String> {
    let s = v.to_string();
    let trimmed = s.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

#[cfg(windows)]
fn variant_to_f64(v: &windows::core::VARIANT) -> Option<f64> {
    use windows::Win32::System::Variant::{VT_I4, VT_R4, VT_R8, VT_UI4};
    unsafe {
        let raw = &v.as_raw().Anonymous.Anonymous;
        match raw.vt {
            vt if vt == VT_R4.0 => return Some(raw.Anonymous.fltVal as f64),
            vt if vt == VT_R8.0 => return Some(raw.Anonymous.dblVal),
            vt if vt == VT_I4.0 => return Some(raw.Anonymous.lVal as f64),
            vt if vt == VT_UI4.0 => return Some(raw.Anonymous.ulVal as f64),
            _ => {}
        }
    }
    v.to_string().trim().parse::<f64>().ok()
}

#[cfg(windows)]
fn variant_to_u64(v: &windows::core::VARIANT) -> Option<u64> {
    use windows::Win32::System::Variant::{VT_I2, VT_I4, VT_I8, VT_UI2, VT_UI4, VT_UI8};
    unsafe {
        let raw = &v.as_raw().Anonymous.Anonymous;
        match raw.vt {
            vt if vt == VT_UI2.0 => return Some(raw.Anonymous.uiVal as u64),
            vt if vt == VT_I2.0 => return Some(raw.Anonymous.iVal.max(0) as u64),
            vt if vt == VT_I4.0 => return Some(raw.Anonymous.lVal.max(0) as u64),
            vt if vt == VT_UI4.0 => return Some(raw.Anonymous.ulVal as u64),
            vt if vt == VT_UI8.0 => return Some(raw.Anonymous.ullVal),
            vt if vt == VT_I8.0 => return Some(raw.Anonymous.llVal.max(0) as u64),
            _ => {}
        }
    }
    v.to_string().trim().parse::<u64>().ok()
}

pub struct WmiHwmClient {
    com_initialized: bool,
    services: Option<windows::Win32::System::Wmi::IWbemServices>,
    cimv2: Option<windows::Win32::System::Wmi::IWbemServices>,
    thermal_zone_supported: bool,
    retry_counter: u32,
}

impl WmiHwmClient {
    pub fn new() -> Self {
        use windows::Win32::Security::PSECURITY_DESCRIPTOR;
        use windows::Win32::System::Com::{
            CoInitializeEx, CoInitializeSecurity, COINIT_MULTITHREADED, EOAC_NONE,
            RPC_C_AUTHN_LEVEL_DEFAULT, RPC_C_IMP_LEVEL_IMPERSONATE,
        };

        let com_ok = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
        unsafe {
            let _ = CoInitializeSecurity(
                PSECURITY_DESCRIPTOR::default(),
                -1,
                None,
                None,
                RPC_C_AUTHN_LEVEL_DEFAULT,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
                None,
            );
        }

        let mut client = Self {
            com_initialized: com_ok,
            services: None,
            cimv2: None,
            thermal_zone_supported: true,
            retry_counter: 0,
        };
        client.try_connect();
        client
    }

    fn connect_namespace(ns: &str) -> Option<windows::Win32::System::Wmi::IWbemServices> {
        use windows::core::BSTR;
        use windows::Win32::System::Com::{
            CoCreateInstance, CoSetProxyBlanket, CLSCTX_INPROC_SERVER, EOAC_NONE,
            RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
        };
        use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
        use windows::Win32::System::Wmi::{IWbemLocator, WbemLocator};

        unsafe {
            let locator: IWbemLocator =
                CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
            let ns_bstr = BSTR::from(ns);
            let svc = locator
                .ConnectServer(
                    &ns_bstr,
                    &BSTR::new(),
                    &BSTR::new(),
                    &BSTR::new(),
                    0,
                    &BSTR::new(),
                    None,
                )
                .ok()?;
            let _ = CoSetProxyBlanket(
                &svc,
                RPC_C_AUTHN_WINNT,
                RPC_C_AUTHZ_NONE,
                None,
                RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
            );
            Some(svc)
        }
    }

    fn try_connect(&mut self) {
        self.services = Self::connect_namespace(r"root\LibreHardwareMonitor")
            .or_else(|| Self::connect_namespace(r"root\OpenHardwareMonitor"));
    }

    pub fn query(&mut self) -> HwmSensors {
        use windows::core::{w, BSTR, VARIANT};
        use windows::Win32::System::Wmi::{
            WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE,
        };

        let mut out = HwmSensors::default();
        if self.services.is_none() {
            self.retry_counter += 1;
            if self.retry_counter % 10 == 1 {
                self.try_connect();
            }
        }

        let Some(ref svc) = self.services else {
            return out;
        };

        unsafe {
            let wql = BSTR::from("WQL");
            let query = BSTR::from("SELECT Name, SensorType, Value FROM Sensor");
            let Ok(enumerator) = svc.ExecQuery(
                &wql,
                &query,
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            ) else {
                self.services = None;
                return out;
            };

            loop {
                let mut objs = [None; 1];
                let mut returned = 0u32;
                let hr = enumerator.Next(WBEM_INFINITE, &mut objs, &mut returned);
                if hr.is_err() || returned == 0 {
                    break;
                }
                let Some(obj) = objs[0].take() else {
                    break;
                };

                let mut v_name = VARIANT::default();
                let mut v_type = VARIANT::default();
                let mut v_val = VARIANT::default();

                if obj.Get(w!("Name"), 0, &mut v_name, None, None).is_ok()
                    && obj
                        .Get(w!("SensorType"), 0, &mut v_type, None, None)
                        .is_ok()
                    && obj.Get(w!("Value"), 0, &mut v_val, None, None).is_ok()
                {
                    let name = variant_to_string(&v_name).unwrap_or_default();
                    let stype = variant_to_string(&v_type).unwrap_or_default();
                    if let Some(val) = variant_to_f64(&v_val) {
                        if !name.is_empty() && val.is_finite() {
                            match stype.as_str() {
                                "Temperature" => {
                                    out.temps.insert(name, val);
                                }
                                "Fan" => {
                                    out.fans.insert(name, val);
                                }
                                "Power" => {
                                    out.power.insert(name, val);
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
        }

        out
    }

    /// Fallback: reads standard Windows ACPI ThermalZone performance counters (works on laptops
    /// and ACPI-enabled boards without third-party apps). Auto-disables if empty/unsupported.
    pub fn query_windows_thermal_zone(&mut self) -> BTreeMap<String, f64> {
        use windows::core::{w, BSTR, VARIANT};
        use windows::Win32::System::Wmi::{
            WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE,
        };

        let mut out = BTreeMap::new();
        if !self.thermal_zone_supported {
            return out;
        }
        if self.cimv2.is_none() {
            self.cimv2 = Self::connect_namespace(r"root\CIMV2");
            if self.cimv2.is_none() {
                self.thermal_zone_supported = false;
                return out;
            }
        }
        let Some(ref svc) = self.cimv2 else {
            return out;
        };

        unsafe {
            let wql = BSTR::from("WQL");
            let query = BSTR::from(
                "SELECT Name, Temperature, HighPrecisionTemperature FROM Win32_PerfFormattedData_Counters_ThermalZoneInformation",
            );
            let Ok(enumerator) = svc.ExecQuery(
                &wql,
                &query,
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            ) else {
                self.thermal_zone_supported = false;
                return out;
            };

            let mut objs = [None; 1];
            let mut returned = 0u32;
            while enumerator
                .Next(WBEM_INFINITE, &mut objs, &mut returned)
                .is_ok()
                && returned > 0
            {
                if let Some(obj) = objs[0].take() {
                    let mut v_name = VARIANT::default();
                    let mut v_hp = VARIANT::default();
                    let mut v_t = VARIANT::default();
                    let _ = obj.Get(w!("Name"), 0, &mut v_name, None, None);
                    let _ = obj.Get(w!("HighPrecisionTemperature"), 0, &mut v_hp, None, None);
                    let _ = obj.Get(w!("Temperature"), 0, &mut v_t, None, None);

                    let temp_c = variant_to_f64(&v_hp)
                        .filter(|&x| x > 2000.0 && x < 4500.0)
                        .map(|x| x / 10.0 - 273.15)
                        .or_else(|| {
                            variant_to_f64(&v_t)
                                .filter(|&x| x > 200.0 && x < 450.0)
                                .map(|x| x - 273.15)
                        });

                    if let Some(c) = temp_c {
                        if c > 15.0 && c < 120.0 {
                            let raw_name = variant_to_string(&v_name).unwrap_or_default();
                            let label = if raw_name.is_empty() {
                                "CPU Thermal Zone".to_string()
                            } else {
                                format!("CPU ({})", raw_name.trim_start_matches(r"\_TZ."))
                            };
                            out.insert(label, c);
                        }
                    }
                }
            }
        }

        if out.is_empty() {
            self.thermal_zone_supported = false;
        }
        out
    }

    pub fn query_ram_speed_mhz() -> Option<u32> {
        use windows::core::{w, BSTR, VARIANT};
        use windows::Win32::System::Wmi::{
            WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE,
        };

        let svc = Self::connect_namespace(r"root\CIMV2")?;
        unsafe {
            let wql = BSTR::from("WQL");
            let query = BSTR::from("SELECT ConfiguredClockSpeed, Speed FROM Win32_PhysicalMemory");
            let enumerator = svc
                .ExecQuery(
                    &wql,
                    &query,
                    WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                    None,
                )
                .ok()?;

            let mut objs = [None; 1];
            let mut returned = 0u32;
            if enumerator
                .Next(WBEM_INFINITE, &mut objs, &mut returned)
                .is_ok()
                && returned > 0
            {
                if let Some(obj) = objs[0].take() {
                    let mut v = VARIANT::default();
                    if obj
                        .Get(w!("ConfiguredClockSpeed"), 0, &mut v, None, None)
                        .is_ok()
                    {
                        if let Some(mhz) = variant_to_f64(&v) {
                            if mhz > 0.0 {
                                return Some(mhz.round() as u32);
                            }
                        }
                    }
                    let mut v2 = VARIANT::default();
                    if obj.Get(w!("Speed"), 0, &mut v2, None, None).is_ok() {
                        if let Some(mhz) = variant_to_f64(&v2) {
                            if mhz > 0.0 {
                                return Some(mhz.round() as u32);
                            }
                        }
                    }
                }
            }
        }
        None
    }

    /// Queries physical storage drives (model, NVMe/SATA SSD/HDD type, health status, size,
    /// and optional temperature/wear via Windows Storage WMI, with Win32_DiskDrive fallback).
    pub fn query_physical_disks() -> Vec<PhysicalDiskInfo> {
        use windows::core::{w, BSTR, VARIANT};
        use windows::Win32::System::Wmi::{
            WBEM_FLAG_FORWARD_ONLY, WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE,
        };

        let mut disks = Vec::new();

        if let Some(svc) = Self::connect_namespace(r"root\Microsoft\Windows\Storage") {
            let mut rel_by_id: HashMap<String, (Option<f64>, Option<u32>)> = HashMap::new();
            unsafe {
                let wql = BSTR::from("WQL");
                let q_rel = BSTR::from(
                    "SELECT DeviceId, Temperature, Wear FROM MSFT_StorageReliabilityCounter",
                );
                if let Ok(en) = svc.ExecQuery(
                    &wql,
                    &q_rel,
                    WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                    None,
                ) {
                    let mut objs = [None; 1];
                    let mut ret = 0u32;
                    while en.Next(WBEM_INFINITE, &mut objs, &mut ret).is_ok() && ret > 0 {
                        if let Some(obj) = objs[0].take() {
                            let mut v_id = VARIANT::default();
                            let mut v_t = VARIANT::default();
                            let mut v_w = VARIANT::default();
                            let _ = obj.Get(w!("DeviceId"), 0, &mut v_id, None, None);
                            let _ = obj.Get(w!("Temperature"), 0, &mut v_t, None, None);
                            let _ = obj.Get(w!("Wear"), 0, &mut v_w, None, None);
                            if let Some(id) = variant_to_string(&v_id) {
                                let t = variant_to_u64(&v_t)
                                    .filter(|&x| x > 0 && x < 120)
                                    .map(|x| x as f64);
                                let wear =
                                    variant_to_u64(&v_w).filter(|&x| x <= 100).map(|x| x as u32);
                                rel_by_id.insert(id, (t, wear));
                            }
                        }
                    }
                }

                let q_pd = BSTR::from(
                    "SELECT DeviceId, FriendlyName, MediaType, BusType, HealthStatus, Size FROM MSFT_PhysicalDisk",
                );
                if let Ok(en) = svc.ExecQuery(
                    &wql,
                    &q_pd,
                    WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                    None,
                ) {
                    let mut objs = [None; 1];
                    let mut ret = 0u32;
                    while en.Next(WBEM_INFINITE, &mut objs, &mut ret).is_ok() && ret > 0 {
                        if let Some(obj) = objs[0].take() {
                            let mut v_id = VARIANT::default();
                            let mut v_name = VARIANT::default();
                            let mut v_media = VARIANT::default();
                            let mut v_bus = VARIANT::default();
                            let mut v_health = VARIANT::default();
                            let mut v_size = VARIANT::default();
                            let _ = obj.Get(w!("DeviceId"), 0, &mut v_id, None, None);
                            let _ = obj.Get(w!("FriendlyName"), 0, &mut v_name, None, None);
                            let _ = obj.Get(w!("MediaType"), 0, &mut v_media, None, None);
                            let _ = obj.Get(w!("BusType"), 0, &mut v_bus, None, None);
                            let _ = obj.Get(w!("HealthStatus"), 0, &mut v_health, None, None);
                            let _ = obj.Get(w!("Size"), 0, &mut v_size, None, None);

                            let name = variant_to_string(&v_name)
                                .unwrap_or_else(|| "Storage Drive".into());
                            let media = variant_to_u64(&v_media).unwrap_or(0);
                            let bus = variant_to_u64(&v_bus).unwrap_or(0);
                            let health_raw = variant_to_u64(&v_health).unwrap_or(5);
                            let size_bytes = variant_to_u64(&v_size).unwrap_or(0);

                            let media_label = match (bus, media) {
                                (17, _) => "NVMe SSD",
                                (7, 4) => "USB SSD",
                                (7, _) => "USB",
                                (11, 4) => "SATA SSD",
                                (_, 4) => "SSD",
                                (11, 3) => "SATA HDD",
                                (_, 3) => "HDD",
                                (_, 5) => "SCM",
                                _ => "Drive",
                            }
                            .to_string();

                            let health = match health_raw {
                                0 => DiskHealth::Healthy,
                                1 => DiskHealth::Warning,
                                2 => DiskHealth::Unhealthy,
                                _ => DiskHealth::Unknown,
                            };

                            let (temp_c, wear_pct) = variant_to_string(&v_id)
                                .and_then(|id| rel_by_id.get(&id).copied())
                                .unwrap_or((None, None));

                            disks.push(PhysicalDiskInfo {
                                name,
                                media_label,
                                health,
                                size_bytes,
                                temp_c,
                                wear_pct,
                            });
                        }
                    }
                }
            }
        }

        if !disks.is_empty() {
            return disks;
        }

        if let Some(svc) = Self::connect_namespace(r"root\CIMV2") {
            unsafe {
                let wql = BSTR::from("WQL");
                let q =
                    BSTR::from("SELECT Model, InterfaceType, Status, Size FROM Win32_DiskDrive");
                if let Ok(en) = svc.ExecQuery(
                    &wql,
                    &q,
                    WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                    None,
                ) {
                    let mut objs = [None; 1];
                    let mut ret = 0u32;
                    while en.Next(WBEM_INFINITE, &mut objs, &mut ret).is_ok() && ret > 0 {
                        if let Some(obj) = objs[0].take() {
                            let mut v_m = VARIANT::default();
                            let mut v_if = VARIANT::default();
                            let mut v_st = VARIANT::default();
                            let mut v_sz = VARIANT::default();
                            let _ = obj.Get(w!("Model"), 0, &mut v_m, None, None);
                            let _ = obj.Get(w!("InterfaceType"), 0, &mut v_if, None, None);
                            let _ = obj.Get(w!("Status"), 0, &mut v_st, None, None);
                            let _ = obj.Get(w!("Size"), 0, &mut v_sz, None, None);

                            let name = variant_to_string(&v_m).unwrap_or_else(|| "Drive".into());
                            let iface = variant_to_string(&v_if).unwrap_or_else(|| "Disk".into());
                            let st = variant_to_string(&v_st).unwrap_or_default().to_lowercase();
                            let health = if st == "ok" {
                                DiskHealth::Healthy
                            } else if st.contains("pred") || st.contains("degrad") {
                                DiskHealth::Warning
                            } else if st.contains("err") || st.contains("fail") {
                                DiskHealth::Unhealthy
                            } else {
                                DiskHealth::Unknown
                            };
                            let size_bytes = variant_to_u64(&v_sz).unwrap_or(0);
                            disks.push(PhysicalDiskInfo {
                                name,
                                media_label: iface,
                                health,
                                size_bytes,
                                temp_c: None,
                                wear_pct: None,
                            });
                        }
                    }
                }
            }
        }

        disks
    }
}

impl Drop for WmiHwmClient {
    fn drop(&mut self) {
        self.services.take();
        self.cimv2.take();
        if self.com_initialized {
            unsafe {
                windows::Win32::System::Com::CoUninitialize();
            }
        }
    }
}

#[cfg(windows)]
fn read_shared_mem_bytes(name: &str) -> Option<Vec<u8>> {
    use windows::core::PCWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Memory::{
        MapViewOfFile, OpenFileMappingW, UnmapViewOfFile, VirtualQuery, FILE_MAP_READ,
        MEMORY_BASIC_INFORMATION,
    };

    let wide = to_wide(name);
    unsafe {
        let handle = OpenFileMappingW(FILE_MAP_READ.0, false, PCWSTR(wide.as_ptr())).ok()?;
        let view = MapViewOfFile(handle, FILE_MAP_READ, 0, 0, 0);
        if view.Value.is_null() {
            let _ = CloseHandle(handle);
            return None;
        }
        let mut mbi = MEMORY_BASIC_INFORMATION::default();
        let queried = VirtualQuery(
            Some(view.Value),
            &mut mbi,
            std::mem::size_of::<MEMORY_BASIC_INFORMATION>(),
        );
        let result = if queried > 0 && mbi.RegionSize > 0 && mbi.RegionSize <= 32 * 1024 * 1024 {
            let slice = std::slice::from_raw_parts(view.Value as *const u8, mbi.RegionSize);
            Some(slice.to_vec())
        } else {
            None
        };
        let _ = UnmapViewOfFile(view);
        let _ = CloseHandle(handle);
        result
    }
}

fn cstr_from_slice(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).trim().to_string()
}

fn read_u32_le(buf: &[u8], off: usize) -> Option<u32> {
    let s = buf.get(off..off + 4)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_f32_le(buf: &[u8], off: usize) -> Option<f32> {
    let s = buf.get(off..off + 4)?;
    Some(f32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn read_f64_le(buf: &[u8], off: usize) -> Option<f64> {
    let s = buf.get(off..off + 8)?;
    Some(f64::from_le_bytes([
        s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7],
    ]))
}

fn query_hwinfo_shared_mem(out: &mut HwmSensors) -> bool {
    let Some(buf) = read_shared_mem_bytes(r"Global\HWiNFO_SENS_SM2")
        .or_else(|| read_shared_mem_bytes(r"Local\HWiNFO_SENS_SM2"))
    else {
        return false;
    };
    if buf.len() < 44 {
        return false;
    }
    let sig = read_u32_le(&buf, 0).unwrap_or(0);
    if sig != 0x5369_5748 && sig != 0x4857_6953 {
        return false;
    }
    let reading_off = read_u32_le(&buf, 32).unwrap_or(0) as usize;
    let reading_sz = read_u32_le(&buf, 36).unwrap_or(0) as usize;
    let reading_cnt = read_u32_le(&buf, 40).unwrap_or(0) as usize;
    if reading_sz < 316 || reading_cnt == 0 || reading_cnt > 4096 {
        return false;
    }

    let mut found_any = false;
    for i in 0..reading_cnt {
        let base = reading_off.saturating_add(i.saturating_mul(reading_sz));
        if base.saturating_add(316) > buf.len() {
            break;
        }
        let r_type = read_u32_le(&buf, base).unwrap_or(0);
        let label_orig = cstr_from_slice(&buf[base + 12..base + 140]);
        let label_user = cstr_from_slice(&buf[base + 140..base + 268]);
        let label = if !label_user.is_empty() {
            label_user
        } else {
            label_orig
        };
        if label.is_empty() {
            continue;
        }
        let Some(val) = read_f64_le(&buf, base + 284) else {
            continue;
        };
        if !val.is_finite() {
            continue;
        }
        match r_type {
            1 if val > 5.0 && val < 140.0 => {
                out.temps.entry(label).or_insert(val);
                found_any = true;
            }
            3 if val > 0.0 && val < 15000.0 => {
                out.fans.entry(label).or_insert(val);
                found_any = true;
            }
            5 if val > 0.0 && val < 2000.0 => {
                out.power.entry(label).or_insert(val);
                found_any = true;
            }
            _ => {}
        }
    }
    found_any
}

fn query_afterburner_shared_mem(out: &mut HwmSensors) -> bool {
    let Some(buf) = read_shared_mem_bytes("MAHMSharedMemory") else {
        return false;
    };
    if buf.len() < 32 {
        return false;
    }
    let sig = read_u32_le(&buf, 0).unwrap_or(0);
    if sig != 0x4D41_484D && sig != 0x4D48_414D {
        return false;
    }
    let hdr_sz = read_u32_le(&buf, 8).unwrap_or(0) as usize;
    let num_entries = read_u32_le(&buf, 12).unwrap_or(0) as usize;
    let entry_sz = read_u32_le(&buf, 16).unwrap_or(0) as usize;
    if hdr_sz < 20 || entry_sz < 1324 || num_entries == 0 || num_entries > 1024 {
        return false;
    }

    let mut found_any = false;
    for i in 0..num_entries {
        let base = hdr_sz.saturating_add(i.saturating_mul(entry_sz));
        if base.saturating_add(1324) > buf.len() {
            break;
        }
        let name = cstr_from_slice(&buf[base..base + 260]);
        let units = cstr_from_slice(&buf[base + 260..base + 520]);
        let Some(val_f32) = read_f32_le(&buf, base + 1300) else {
            continue;
        };
        let val = val_f32 as f64;
        if name.is_empty() || !val.is_finite() || val.abs() > 1e8 {
            continue;
        }
        let low_name = name.to_lowercase();
        let low_units = units.to_lowercase();
        if (low_units.ends_with('c') || low_name.contains("temperature"))
            && val > 5.0
            && val < 140.0
        {
            out.temps.entry(name).or_insert(val);
            found_any = true;
        } else if low_units == "rpm" && val > 0.0 && val < 15000.0 {
            out.fans.entry(name).or_insert(val);
            found_any = true;
        } else if low_units == "w" && val > 0.0 && val < 2000.0 {
            out.power.entry(name).or_insert(val);
            found_any = true;
        }
    }
    found_any
}

fn query_coretemp_shared_mem(out: &mut HwmSensors) -> bool {
    let Some(buf) = read_shared_mem_bytes("CoreTempMappingObject") else {
        return false;
    };
    if buf.len() < 2686 {
        return false;
    }
    let core_cnt = read_u32_le(&buf, 1536).unwrap_or(0) as usize;
    let cpu_cnt = read_u32_le(&buf, 1540).unwrap_or(1).max(1) as usize;
    let total = core_cnt.saturating_mul(cpu_cnt).min(256);
    if total == 0 {
        return false;
    }
    let tj_max = read_u32_le(&buf, 1024).unwrap_or(100) as f64;
    let is_f = buf[2684] != 0;
    let is_delta = buf[2685] != 0;

    let mut max_temp: Option<f64> = None;
    for i in 0..total {
        let Some(raw) = read_f32_le(&buf, 1544 + i * 4) else {
            break;
        };
        if !raw.is_finite() || raw == 0.0 {
            continue;
        }
        let mut c = raw as f64;
        if is_delta {
            c = tj_max - c;
        }
        if is_f {
            c = (c - 32.0) * 5.0 / 9.0;
        }
        if c > 5.0 && c < 140.0 {
            max_temp = Some(match max_temp {
                Some(prev) => prev.max(c),
                None => c,
            });
        }
    }
    if let Some(t) = max_temp {
        out.temps
            .entry("CPU Package (Core Temp)".into())
            .or_insert(t);
        return true;
    }
    false
}

/// Queries live CPU/motherboard/fan/power sensors from running shared-memory providers
/// (HWiNFO64, MSI Afterburner, Core Temp) with zero admin rights and negligible overhead.
pub fn query_shared_mem_sensors() -> HwmSensors {
    let mut out = HwmSensors::default();
    if query_hwinfo_shared_mem(&mut out) {
        return out;
    }
    let _ = query_afterburner_shared_mem(&mut out);
    if out.temps.is_empty() {
        let _ = query_coretemp_shared_mem(&mut out);
    }
    out
}
