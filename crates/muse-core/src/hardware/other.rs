//! Non-Windows detection. Muse AI ships for Windows; this keeps the core runnable and
//! testable on Linux development machines with the same "never guess" rule.
use super::*;
use std::fs::read_to_string;

pub struct GpuCounters;
impl GpuCounters {
    pub fn open() -> Option<Self> {
        None
    }
    pub fn sample(&mut self) -> (Option<f32>, Option<u64>) {
        (None, None)
    }
}

pub fn cpu_clock() -> (Option<u64>, Option<u64>) {
    let khz = |f: &str| read_to_string(format!("/sys/devices/system/cpu/cpu0/cpufreq/{f}")).ok()?.trim().parse::<u64>().ok().map(|k| k / 1000);
    (khz("cpuinfo_max_freq"), khz("scaling_cur_freq"))
}

pub fn gpus() -> Vec<Gpu> {
    let hex = |p: std::path::PathBuf| u32::from_str_radix(read_to_string(p).ok()?.trim().trim_start_matches("0x"), 16).ok();
    let Ok(dir) = std::fs::read_dir("/sys/bus/pci/devices") else { return vec![] };
    dir.flatten()
        .filter(|e| hex(e.path().join("class")).is_some_and(|c| c >> 16 == 0x03))
        .filter_map(|e| {
            let v = vendor_name(hex(e.path().join("vendor"))?);
            if v == "Unknown" {
                return None; // emulated display adapters
            }
            let vram = read_to_string(e.path().join("mem_info_vram_total")).ok().and_then(|s| s.trim().parse().ok());
            Some(Gpu { vendor: v.into(), name: format!("{v} graphics"), vram_total: vram, source: "sysfs".into(), ..Default::default() })
        })
        .collect()
}

pub fn vram_fallback(_: &str) -> Option<u64> {
    None
}

pub fn has_library(id: &str) -> bool {
    let names: &[&str] = match id {
        "vulkan" => &["libvulkan.so.1"],
        "rocm" => &["libamdhip64.so", "libamdhip64.so.6"],
        _ => return false,
    };
    ["/usr/lib/x86_64-linux-gnu", "/usr/lib64", "/usr/lib", "/opt/rocm/lib"].iter().any(|d| names.iter().any(|n| Path::new(d).join(n).exists()))
}

pub fn os() -> Os {
    Os { name: sysinfo::System::name().ok(), version: sysinfo::System::os_version().ok(), build: sysinfo::System::kernel_version().ok(), arch: std::env::consts::ARCH.into(), dependencies: vec![] }
}
