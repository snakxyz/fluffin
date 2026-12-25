//! NVIDIA telemetry through NVML (loaded from the driver at run time), with
//! `nvidia-smi` as a second method when NVML cannot be loaded.
use super::Gpu;
use nvml_wrapper::{enum_wrappers::device::TemperatureSensor, Nvml};

pub struct Nvidia(Nvml);

impl Nvidia {
    pub fn open() -> Option<Self> {
        Nvml::init().map_err(|e| tracing::debug!("NVML unavailable: {e}")).ok().map(Self)
    }
    pub fn cuda_version(&self) -> Option<String> {
        let v = self.0.sys_cuda_driver_version().ok()?;
        Some(format!("{}.{}", v / 1000, v % 1000 / 10))
    }
    pub fn gpus(&self) -> Vec<Gpu> {
        let driver = self.0.sys_driver_version().ok();
        (0..self.0.device_count().unwrap_or(0))
            .filter_map(|i| {
                let d = self.0.device_by_index(i).ok()?;
                let mem = d.memory_info().ok();
                Some(Gpu {
                    index: i,
                    vendor: "NVIDIA".into(),
                    name: d.name().ok()?,
                    kind: "discrete".into(),
                    vram_total: mem.as_ref().map(|m| m.total),
                    vram_used: mem.as_ref().map(|m| m.used),
                    driver: driver.clone(),
                    utilization: d.utilization_rates().ok().map(|u| u.gpu as f32),
                    temperature: d.temperature(TemperatureSensor::Gpu).ok(),
                    source: "NVML".into(),
                    ..Default::default()
                })
            })
            .collect()
    }
}

pub fn from_smi() -> Vec<Gpu> {
    let exe = if cfg!(windows) {
        std::env::var_os("SystemRoot").map(|r| std::path::Path::new(&r).join("System32").join("nvidia-smi.exe")).filter(|p| p.is_file())
    } else {
        crate::util::find_on_path("nvidia-smi")
    };
    let Some(exe) = exe else { return vec![] };
    let mut c = std::process::Command::new(exe);
    c.args(["--query-gpu=index,name,memory.total,memory.used,driver_version,utilization.gpu,temperature.gpu", "--format=csv,noheader,nounits"]);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000);
    }
    c.output().map(|o| parse_smi(&String::from_utf8_lossy(&o.stdout))).unwrap_or_default()
}

pub fn parse_smi(csv: &str) -> Vec<Gpu> {
    csv.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(',').map(str::trim).collect();
            if f.len() != 7 {
                return None;
            }
            let mib = |s: &str| s.parse::<u64>().ok().map(|m| m << 20);
            Some(Gpu {
                index: f[0].parse().ok()?,
                vendor: "NVIDIA".into(),
                name: f[1].into(),
                kind: "discrete".into(),
                vram_total: mib(f[2]),
                vram_used: mib(f[3]),
                driver: Some(f[4].to_string()).filter(|s| !s.starts_with('[')),
                utilization: f[5].parse().ok(),
                temperature: f[6].parse().ok(),
                source: "nvidia-smi".into(),
                ..Default::default()
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn smi_csv() {
        let g = super::parse_smi("0, NVIDIA GeForce RTX 4070, 12282, 1033, 566.14, 7, 41\n1, Tesla P4, 7680, 2, 566.14, [N/A], [N/A]\ngarbage\n");
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].vram_total, Some(12282 << 20));
        assert_eq!((g[0].temperature, g[1].temperature, g[1].utilization), (Some(41), None, None));
    }
}
