//! Windows detection: DXGI for adapters (correct 64-bit memory sizes), the display
//! driver registry keys as a second method, PDH counters for live GPU load on any vendor.
use super::*;
use ::windows::core::{Interface, PCWSTR};
use ::windows::Win32::Graphics::Dxgi::*;
use ::windows::Win32::System::Performance::*;
use ::windows::Win32::System::Power::*;
use winreg::{enums::*, RegKey};

pub fn cpu_clock() -> (Option<u64>, Option<u64>) {
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Info {
        number: u32,
        max_mhz: u32,
        current_mhz: u32,
        mhz_limit: u32,
        max_idle_state: u32,
        current_idle_state: u32,
    }
    let n = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1).max(64);
    let mut buf = vec![Info::default(); n];
    // SAFETY: buf is a writable array of PROCESSOR_POWER_INFORMATION-shaped entries and its byte length is passed.
    let st = unsafe { CallNtPowerInformation(ProcessorInformation, None, 0, Some(buf.as_mut_ptr().cast()), (n * std::mem::size_of::<Info>()) as u32) };
    if st.is_err() {
        return (None, None);
    }
    let pick = |f: fn(&Info) -> u32| buf.iter().map(f).max().filter(|v| *v > 0).map(u64::from);
    (pick(|i| i.max_mhz), pick(|i| i.current_mhz))
}

pub fn gpus() -> Vec<Gpu> {
    let mut out = vec![];
    // SAFETY: standard DXGI enumeration; COM pointers are owned and released by the wrappers.
    unsafe {
        let Ok(f) = CreateDXGIFactory1::<IDXGIFactory1>() else { return registry_gpus() };
        let mut i = 0;
        while let Ok(a) = f.EnumAdapters1(i) {
            i += 1;
            let Ok(d) = a.GetDesc1() else { continue };
            if d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 || d.VendorId == 0x1414 {
                continue; // Microsoft Basic Render Driver is not a graphics card
            }
            let name = String::from_utf16_lossy(&d.Description).trim_end_matches('\0').trim().to_string();
            let driver = a.CheckInterfaceSupport(&IDXGIDevice::IID).ok().map(|v| {
                let v = v as u64;
                format!("{}.{}.{}.{}", v >> 48, v >> 32 & 0xffff, v >> 16 & 0xffff, v & 0xffff)
            });
            out.push(Gpu {
                index: out.len() as u32,
                vendor: vendor_name(d.VendorId).into(),
                name,
                vram_total: Some(d.DedicatedVideoMemory as u64).filter(|v| *v > 0),
                shared_total: Some(d.SharedSystemMemory as u64).filter(|v| *v > 0),
                driver,
                source: "DXGI".into(),
                ..Default::default()
            });
        }
    }
    let reg = registry_gpus();
    if out.is_empty() {
        return reg;
    }
    for g in &mut out {
        if g.driver.is_none() {
            g.driver = reg.iter().find(|r| r.name == g.name).and_then(|r| r.driver.clone());
        }
    }
    out
}

fn registry_gpus() -> Vec<Gpu> {
    let class = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let Ok(k) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(class, KEY_READ) else { return vec![] };
    k.enum_keys()
        .flatten()
        .filter(|n| n.len() == 4 && n.bytes().all(|b| b.is_ascii_digit()))
        .filter_map(|n| {
            let s = k.open_subkey_with_flags(n, KEY_READ).ok()?;
            let name: String = s.get_value("DriverDesc").ok()?;
            let id: String = s.get_value("MatchingDeviceId").unwrap_or_default();
            let ven = id.to_lowercase().split("ven_").nth(1).and_then(|v| u32::from_str_radix(v.get(..4)?, 16).ok())?;
            Some(Gpu {
                vendor: vendor_name(ven).into(),
                name,
                vram_total: s.get_value::<u64, _>("HardwareInformation.qwMemorySize").ok().filter(|v| *v > 0),
                driver: s.get_value("DriverVersion").ok(),
                source: "Registry".into(),
                ..Default::default()
            })
        })
        .filter(|g| g.vendor != "Microsoft" && g.vendor != "Unknown")
        .collect()
}

pub fn vram_fallback(name: &str) -> Option<u64> {
    registry_gpus().into_iter().find(|g| g.name == name).and_then(|g| g.vram_total)
}

pub fn has_library(id: &str) -> bool {
    let file = match id {
        "vulkan" => "vulkan-1.dll",
        "rocm" => "amdhip64_6.dll",
        _ => return false,
    };
    let Some(root) = std::env::var_os("SystemRoot") else { return false };
    let sys = Path::new(&root).join("System32");
    sys.join(file).is_file() || id == "rocm" && (sys.join("amdhip64.dll").is_file() || sys.join("amdhip64_7.dll").is_file())
}

/// Version of the installed Visual C++ runtime, which the official llama.cpp build needs.
pub fn vc_runtime() -> Option<String> {
    let k = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(r"SOFTWARE\Microsoft\VisualStudio\14.0\VC\Runtimes\x64", KEY_READ).ok()?;
    k.get_value("Version").ok()
}

pub fn os() -> Os {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let cur = hklm.open_subkey_with_flags(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion", KEY_READ).ok();
    let s = |k: &str| cur.as_ref().and_then(|c| c.get_value::<String, _>(k).ok());
    let build = s("CurrentBuildNumber");
    let ubr = cur.as_ref().and_then(|c| c.get_value::<u32, _>("UBR").ok());
    let n: u32 = build.as_deref().and_then(|b| b.parse().ok()).unwrap_or(0);
    // The registry still says "Windows 10" on Windows 11; the build number is authoritative.
    let name = s("ProductName").map(|p| if n >= 22000 { p.replace("Windows 10", "Windows 11") } else { p });
    let vc = vc_runtime();
    let wv = r"Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";
    let webview = hklm
        .open_subkey_with_flags(format!(r"SOFTWARE\WOW6432Node\{wv}"), KEY_READ)
        .or_else(|_| RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(format!(r"Software\{wv}"), KEY_READ))
        .ok()
        .and_then(|k| k.get_value("pv").ok());
    Os {
        name,
        version: s("DisplayVersion").or_else(|| s("ReleaseId")),
        build: build.map(|b| ubr.map(|u| format!("{b}.{u}")).unwrap_or(b)),
        arch: std::env::consts::ARCH.into(),
        dependencies: vec![
            Dependency { name: "WebView2 runtime".into(), status: webview },
            Dependency { name: "Visual C++ runtime (x64)".into(), status: vc },
        ],
    }
}

/// Live GPU load and dedicated memory for every vendor, from the same counters Task Manager uses.
pub struct GpuCounters {
    query: PDH_HQUERY,
    util: PDH_HCOUNTER,
    mem: PDH_HCOUNTER,
}
// SAFETY: PDH query handles may be used from any thread; access is exclusive through &mut self.
unsafe impl Send for GpuCounters {}

impl GpuCounters {
    pub fn open() -> Option<Self> {
        let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        // SAFETY: out-pointers reference live locals; strings are NUL terminated and outlive the calls.
        unsafe {
            let mut query = PDH_HQUERY::default();
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut query) != 0 {
                return None;
            }
            let (mut util, mut mem) = (PDH_HCOUNTER::default(), PDH_HCOUNTER::default());
            let a = PdhAddEnglishCounterW(query, PCWSTR(w(r"\GPU Engine(*)\Utilization Percentage").as_ptr()), 0, &mut util);
            let b = PdhAddEnglishCounterW(query, PCWSTR(w(r"\GPU Adapter Memory(*)\Dedicated Usage").as_ptr()), 0, &mut mem);
            if a != 0 || b != 0 {
                PdhCloseQuery(query);
                return None;
            }
            PdhCollectQueryData(query);
            Some(Self { query, util, mem })
        }
    }

    /// (busiest engine type in percent, dedicated bytes of the most used adapter)
    pub fn sample(&mut self) -> (Option<f32>, Option<u64>) {
        // SAFETY: the query is open for the lifetime of self.
        if unsafe { PdhCollectQueryData(self.query) } != 0 {
            return (None, None);
        }
        let mut engines = std::collections::HashMap::<String, f64>::new();
        let u = Self::array(self.util);
        for (name, v) in u.iter().flatten() {
            let key = name.split("engtype_").nth(1).unwrap_or("other").to_string();
            *engines.entry(key).or_default() += v;
        }
        let util = u.is_some().then(|| engines.values().cloned().fold(0.0, f64::max).min(100.0) as f32);
        let mem = Self::array(self.mem).and_then(|m| m.into_iter().map(|(_, v)| v as u64).max());
        (util, mem)
    }

    fn array(c: PDH_HCOUNTER) -> Option<Vec<(String, f64)>> {
        // SAFETY: first call asks for the size; the second gets a buffer of that size, aligned for the item type.
        // Names point into the same buffer and are copied out before it is freed.
        unsafe {
            let (mut bytes, mut count) = (0u32, 0u32);
            PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut bytes, &mut count, None);
            if bytes == 0 {
                return None;
            }
            let item = std::mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            let mut buf: Vec<PDH_FMT_COUNTERVALUE_ITEM_W> = Vec::with_capacity(bytes as usize / item + 1);
            if PdhGetFormattedCounterArrayW(c, PDH_FMT_DOUBLE, &mut bytes, &mut count, Some(buf.as_mut_ptr())) != 0 {
                return None;
            }
            let items = std::slice::from_raw_parts(buf.as_ptr(), count as usize);
            Some(items.iter().map(|i| (i.szName.to_string().unwrap_or_default(), i.FmtValue.Anonymous.doubleValue)).collect())
        }
    }
}

impl Drop for GpuCounters {
    fn drop(&mut self) {
        // SAFETY: closes the handle opened in open(); not used afterwards.
        unsafe { PdhCloseQuery(self.query) };
    }
}
