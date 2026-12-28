//! Live readings from the CPU, memory, GPU and battery.
use nvml_wrapper::{Nvml, enum_wrappers::device::{Clock, TemperatureSensor}};
use std::{collections::HashSet, mem, time::{Duration, Instant}};
use sysinfo::System;
use windows_sys::Win32::{Foundation::FILETIME, System::{SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX}, Threading::GetSystemTimes}};
use windows_sys::Win32::{Storage::FileSystem::GetDiskFreeSpaceExW, System::Performance::*};
use windows_sys::Win32::System::Power::{CallNtPowerInformation, GetSystemPowerStatus, SYSTEM_BATTERY_STATE, SYSTEM_POWER_STATUS, SystemBatteryState};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gpu {
    pub name: String,
    pub temp: u32,
    pub load: u32,
    pub mhz: u32,
    pub memory_mhz: u32,
    pub memory_used: u64,
    pub memory_total: u64,
    pub watts: f32,
    /// Read from NVIDIA's driver. Other GPUs only give their name, load and sometimes temperature.
    pub nvidia: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Battery {
    pub percent: Option<u8>,
    pub plugged_in: bool,
    /// Positive while charging, negative while in use.
    pub watts: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Cpu {
    pub name: String,
    pub load: f32,
    pub threads: u32,
    pub mhz: u32,
    pub disk_used: u64,
    pub disk_total: u64,
    pub memory_used: u64,
    pub memory_total: u64,
}

pub struct Sensors {
    /// Only used to list processes.
    pub system: System,
    nvml: Option<Nvml>,
    /// When NVIDIA's driver was last looked for without success.
    no_nvml: Option<Instant>,
    other_gpu: Option<OtherGpu>,
    cpu_name: String,
    cpu_times: Option<(u64, u64)>,
    speed: Option<Counter>,
    base_mhz: f64,
    /// Only the one that works is kept. Empty until power is first asked for.
    cpu_power: Option<Vec<Counter>>,
}

impl Default for Sensors {
    fn default() -> Self {
        Self {
            system: System::new().expect("Windows is supported by sysinfo"),
            nvml: None,
            no_nvml: None,
            other_gpu: None,
            cpu_name: crate::system::cpu_name(),
            cpu_times: cpu_times(),
            speed: Counter::open("\\Processor Information(_Total)\\% Processor Performance"),
            base_mhz: crate::system::cpu_base_mhz().unwrap_or(0) as f64,
            cpu_power: None,
        }
    }
}

fn system_disk() -> (u64, u64) {
    let root: Vec<u16> = std::env::var("SystemDrive").unwrap_or("C:".into()).encode_utf16().chain([92, 0]).collect();
    let (mut free, mut total) = (0u64, 0u64);
    unsafe { GetDiskFreeSpaceExW(root.as_ptr(), std::ptr::null_mut(), &mut total, &mut free) };
    (total.saturating_sub(free), total)
}

/// A processor runs faster than its base speed, so its counter passes 100.
const NO_CAP: u32 = 0x8000;

/// One of Windows' performance counters.
struct Counter {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
}
unsafe impl Send for Counter {}

impl Counter {
    fn open(path: &str) -> Option<Self> {
        let path: Vec<u16> = path.encode_utf16().chain([0]).collect();
        unsafe {
            let mut query = mem::zeroed();
            if PdhOpenQueryW(std::ptr::null(), 0, &mut query) != 0 {
                return None;
            }
            let mut counter = mem::zeroed();
            if PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut counter) != 0 {
                PdhCloseQuery(query);
                return None;
            }
            PdhCollectQueryData(query);
            Some(Self { query, counter })
        }
    }
    fn read(&self) -> Option<f64> {
        unsafe {
            let mut value: PDH_FMT_COUNTERVALUE = mem::zeroed();
            PdhCollectQueryData(self.query);
            let ok = PdhGetFormattedCounterValue(self.counter, PDH_FMT_DOUBLE | NO_CAP, std::ptr::null_mut(), &mut value);
            (ok == 0).then(|| value.Anonymous.doubleValue)
        }
    }
}
impl Drop for Counter {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}

/// The names processors give their power reading, in milliwatts.
const CPU_POWER: [&str; 5] = ["RAPL_Package0_PKG", "Apu Power", "CPU Power", "Socket Power", "Current Socket Power"];

/// A GPU that is not NVIDIA's: what Windows itself knows about it. This does not wake the GPU.
struct OtherGpu {
    name: String,
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
}
unsafe impl Send for OtherGpu {}

/// A dedicated GPU if there is one, else the one in the processor.
fn pick_gpu(names: Vec<String>) -> Option<String> {
    let real = |n: &&String| !n.to_ascii_uppercase().contains("MICROSOFT") && !n.to_ascii_uppercase().contains("VIRTUAL");
    names.iter().find(|n| crate::gpu::is_dedicated(n)).or_else(|| names.iter().find(real)).cloned()
}

impl OtherGpu {
    fn new() -> Option<Self> {
        let name = pick_gpu(crate::system::graphics_adapters())?;
        let path: Vec<u16> = "\\GPU Engine(*engtype_3D)\\Utilization Percentage\0".encode_utf16().collect();
        unsafe {
            let mut query = mem::zeroed();
            if PdhOpenQueryW(std::ptr::null(), 0, &mut query) != 0 {
                return None;
            }
            let mut gpu = Self { name, query, counter: mem::zeroed() };
            if PdhAddEnglishCounterW(query, path.as_ptr(), 0, &mut gpu.counter) != 0 {
                return None;
            }
            PdhCollectQueryData(query);
            Some(gpu)
        }
    }
    /// The 3D work of all programs together, in percent.
    fn load(&self) -> u32 {
        unsafe {
            PdhCollectQueryData(self.query);
            let (mut bytes, mut count) = (0, 0);
            PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, std::ptr::null_mut());
            // The names behind the values share the buffer, and it must be aligned for the values.
            let mut buffer = vec![0u64; bytes as usize / 8 + 1];
            let items = buffer.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
            if bytes == 0 || PdhGetFormattedCounterArrayW(self.counter, PDH_FMT_DOUBLE, &mut bytes, &mut count, items) != 0 {
                return 0;
            }
            let values = std::slice::from_raw_parts(items, count as usize);
            let sum: f64 = values.iter().map(|v| v.FmtValue.Anonymous.doubleValue.max(0.0)).sum();
            sum.min(100.0) as u32
        }
    }
}
impl Drop for OtherGpu {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
}

/// NVIDIA's driver reports about 590 W while a laptop's GPU sleeps. No laptop GPU comes near that, so it counts as off.
fn gpu_watts(milliwatts: u32) -> f32 {
    if milliwatts > 300_000 { 0.0 } else { milliwatts as f32 / 1000.0 }
}

/// Idle and total CPU time since the PC started.
fn cpu_times() -> Option<(u64, u64)> {
    let join = |t: FILETIME| (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64;
    unsafe {
        let (mut idle, mut kernel, mut user): (FILETIME, FILETIME, FILETIME) = mem::zeroed();
        // Kernel time already includes idle time.
        (GetSystemTimes(&mut idle, &mut kernel, &mut user) != 0).then(|| (join(idle), join(kernel) + join(user)))
    }
}

/// Share of time the CPU was busy between two readings, in percent.
fn busy(before: (u64, u64), now: (u64, u64)) -> f32 {
    let total = now.1.saturating_sub(before.1);
    let idle = now.0.saturating_sub(before.0).min(total);
    if total == 0 { 0.0 } else { (total - idle) as f32 * 100.0 / total as f32 }
}

impl Sensors {
    pub fn cpu(&mut self) -> Cpu {
        let now = cpu_times();
        let load = self.cpu_times.zip(now).map_or(0.0, |(a, b)| busy(a, b));
        self.cpu_times = now;
        let mut memory: MEMORYSTATUSEX = unsafe { mem::zeroed() };
        memory.dwLength = mem::size_of_val(&memory) as u32;
        unsafe { GlobalMemoryStatusEx(&mut memory) };
        let (disk_used, disk_total) = system_disk();
        Cpu {
            mhz: self.speed.as_ref().and_then(Counter::read).map_or(0, |share| (share * self.base_mhz / 100.0) as u32),
            disk_used,
            disk_total,
            name: self.cpu_name.clone(),
            load,
            threads: std::thread::available_parallelism().map_or(0, |n| n.get() as u32),
            memory_used: memory.ullTotalPhys.saturating_sub(memory.ullAvailPhys),
            memory_total: memory.ullTotalPhys,
        }
    }

    /// Power of the whole processor in watts, where the laptop measures it. The first call always gives `None`.
    pub fn cpu_watts(&mut self) -> Option<f32> {
        let meters = self.cpu_power.get_or_insert_with(|| CPU_POWER.iter().filter_map(|n| Counter::open(&format!("\\Energy Meter({n})\\Power"))).collect());
        let (at, milliwatts) = meters.iter().enumerate().find_map(|(i, m)| Some((i, m.read().filter(|mw| *mw > 0.0)?)))?;
        if meters.len() > 1 {
            *meters = vec![meters.swap_remove(at)];
        }
        Some(milliwatts as f32 / 1000.0).filter(|w| *w < 500.0)
    }

    /// Programs using the NVIDIA GPU right now.
    pub fn gpu_processes(&self) -> HashSet<u32> {
        let Some(device) = self.nvml.as_ref().and_then(|n| n.device_by_index(0).ok()) else { return HashSet::new() };
        let mut all = device.running_graphics_processes().unwrap_or_default();
        all.extend(device.running_compute_processes().unwrap_or_default());
        all.into_iter().map(|p| p.pid).collect()
    }

    /// Reading the GPU keeps it awake, so callers skip this while the window is hidden.
    /// `temp` is what the firmware says, for GPUs whose driver tells nothing.
    pub fn gpu(&mut self, temp: Option<u16>) -> Option<Gpu> {
        let nvidia = self.nvidia();
        if nvidia.is_some() {
            return nvidia;
        }
        if self.other_gpu.is_none() {
            self.other_gpu = OtherGpu::new();
        }
        let other = self.other_gpu.as_ref()?;
        Some(Gpu { name: other.name.clone(), load: other.load(), temp: temp.unwrap_or(0) as u32, ..Default::default() })
    }

    fn nvidia(&mut self) -> Option<Gpu> {
        if self.nvml.is_none() && self.no_nvml.is_none_or(|t| t.elapsed() > Duration::from_secs(30)) {
            self.nvml = Nvml::init().ok();
            self.no_nvml = self.nvml.is_none().then(Instant::now);
        }
        let device = self.nvml.as_ref()?.device_by_index(0).ok()?;
        let memory = device.memory_info().ok();
        Some(Gpu {
            nvidia: true,
            name: device.name().unwrap_or_default(),
            temp: device.temperature(TemperatureSensor::Gpu).ok()?,
            load: device.utilization_rates().map(|u| u.gpu).unwrap_or(0),
            mhz: device.clock_info(Clock::Graphics).unwrap_or(0),
            memory_mhz: device.clock_info(Clock::Memory).unwrap_or(0),
            memory_used: memory.as_ref().map_or(0, |m| m.used),
            memory_total: memory.as_ref().map_or(0, |m| m.total),
            watts: device.power_usage().map_or(0.0, gpu_watts),
        })
    }

    /// Lets go of the NVIDIA driver so the GPU can sleep or be powered off.
    pub fn release_gpu(&mut self) {
        self.nvml = None;
        self.no_nvml = None;
        self.other_gpu = None;
    }
}

pub fn battery() -> Battery {
    unsafe {
        let mut status: SYSTEM_POWER_STATUS = mem::zeroed();
        if GetSystemPowerStatus(&mut status) == 0 {
            return Battery { plugged_in: true, ..Default::default() };
        }
        let mut detail: SYSTEM_BATTERY_STATE = mem::zeroed();
        let size = mem::size_of_val(&detail) as u32;
        let ok = CallNtPowerInformation(SystemBatteryState, std::ptr::null(), 0, &mut detail as *mut _ as *mut _, size);
        // An unknown rate is reported as the smallest i32.
        let rate = detail.Rate as i32;
        Battery {
            percent: (status.BatteryLifePercent <= 100).then_some(status.BatteryLifePercent),
            plugged_in: status.ACLineStatus != 0,
            watts: if ok == 0 && rate != i32::MIN { rate as f32 / 1000.0 } else { 0.0 },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dedicated_gpu_is_preferred() {
        let pick = |names: &[&str]| pick_gpu(names.iter().map(|n| n.to_string()).collect());
        assert_eq!(pick(&["AMD Radeon(TM) Graphics", "AMD Radeon RX 7600S"]).unwrap(), "AMD Radeon RX 7600S");
        assert_eq!(pick(&["Microsoft Basic Render Driver", "Intel(R) Iris(R) Xe Graphics"]).unwrap(), "Intel(R) Iris(R) Xe Graphics");
        assert_eq!(pick(&["Parsec Virtual Display"]), None);
    }

    /// Windows' own counters work on every PC, so this runs here too.
    #[test]
    fn other_gpus_can_be_read() {
        let gpu = OtherGpu::new().expect("this PC has a GPU");
        std::thread::sleep(Duration::from_millis(200));
        assert!(!gpu.name.is_empty() && gpu.load() <= 100);
    }

    /// Not every PC measures this, so only a wrong answer fails.
    #[test]
    fn processor_power_is_in_watts() {
        let mut sensors = Sensors::default();
        sensors.cpu_watts();
        std::thread::sleep(Duration::from_millis(1100));
        let watts = sensors.cpu_watts();
        println!("{watts:?} W");
        assert!(watts.is_none_or(|w| (0.5..300.0).contains(&w)));
    }

    #[test]
    fn a_sleeping_gpu_does_not_use_590_watts() {
        assert_eq!([590_000, 752_000, 1_500, 175_000].map(gpu_watts), [0.0, 0.0, 1.5, 175.0]);
    }

    #[test]
    fn cpu_load_comes_from_idle_time() {
        assert_eq!(busy((100, 1000), (150, 1200)), 75.0);
        assert_eq!(busy((5, 5), (5, 5)), 0.0);
    }
}
