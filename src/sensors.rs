//! Live readings from the CPU, memory, NVIDIA GPU and battery.
use nvml_wrapper::{Nvml, enum_wrappers::device::{Clock, TemperatureSensor}};
use std::{collections::HashSet, mem};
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
    cpu_name: String,
    cpu_times: Option<(u64, u64)>,
    speed: Option<SpeedCounter>,
}

impl Default for Sensors {
    fn default() -> Self {
        Self {
            system: System::new().expect("Windows is supported by sysinfo"),
            nvml: None,
            cpu_name: crate::system::cpu_name(),
            cpu_times: cpu_times(),
            speed: SpeedCounter::new(),
        }
    }
}

fn system_disk() -> (u64, u64) {
    let root: Vec<u16> = std::env::var("SystemDrive").unwrap_or("C:".into()).encode_utf16().chain([92, 0]).collect();
    let (mut free, mut total) = (0u64, 0u64);
    unsafe { GetDiskFreeSpaceExW(root.as_ptr(), std::ptr::null_mut(), &mut total, &mut free) };
    (total.saturating_sub(free), total)
}

/// Windows' processor speed counter: a percentage of the base speed.
const NO_CAP: u32 = 0x8000;

struct SpeedCounter {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
    base_mhz: f64,
}
unsafe impl Send for SpeedCounter {}

impl SpeedCounter {
    fn new() -> Option<Self> {
        let path: Vec<u16> = "\\Processor Information(_Total)\\% Processor Performance\0".encode_utf16().collect();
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
            Some(Self { query, counter, base_mhz: crate::system::cpu_base_mhz()? as f64 })
        }
    }
    fn read(&self) -> u32 {
        unsafe {
            let mut value: PDH_FMT_COUNTERVALUE = mem::zeroed();
            PdhCollectQueryData(self.query);
            let ok = PdhGetFormattedCounterValue(self.counter, PDH_FMT_DOUBLE | NO_CAP, std::ptr::null_mut(), &mut value);
            if ok == 0 { (value.Anonymous.doubleValue * self.base_mhz / 100.0) as u32 } else { 0 }
        }
    }
}
impl Drop for SpeedCounter {
    fn drop(&mut self) {
        unsafe { PdhCloseQuery(self.query) };
    }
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
            mhz: self.speed.as_ref().map_or(0, SpeedCounter::read),
            disk_used,
            disk_total,
            name: self.cpu_name.clone(),
            load,
            threads: std::thread::available_parallelism().map_or(0, |n| n.get() as u32),
            memory_used: memory.ullTotalPhys.saturating_sub(memory.ullAvailPhys),
            memory_total: memory.ullTotalPhys,
        }
    }

    /// Programs using the NVIDIA GPU right now.
    pub fn gpu_processes(&self) -> HashSet<u32> {
        let Some(device) = self.nvml.as_ref().and_then(|n| n.device_by_index(0).ok()) else { return HashSet::new() };
        let mut all = device.running_graphics_processes().unwrap_or_default();
        all.extend(device.running_compute_processes().unwrap_or_default());
        all.into_iter().map(|p| p.pid).collect()
    }

    /// Reading the NVIDIA GPU keeps it awake, so callers skip this while the window is hidden.
    pub fn gpu(&mut self) -> Option<Gpu> {
        if self.nvml.is_none() {
            self.nvml = Nvml::init().ok();
        }
        let device = self.nvml.as_ref()?.device_by_index(0).ok()?;
        let memory = device.memory_info().ok();
        Some(Gpu {
            name: device.name().unwrap_or_default(),
            temp: device.temperature(TemperatureSensor::Gpu).ok()?,
            load: device.utilization_rates().map(|u| u.gpu).unwrap_or(0),
            mhz: device.clock_info(Clock::Graphics).unwrap_or(0),
            memory_mhz: device.clock_info(Clock::Memory).unwrap_or(0),
            memory_used: memory.as_ref().map_or(0, |m| m.used),
            memory_total: memory.as_ref().map_or(0, |m| m.total),
            watts: device.power_usage().map_or(0.0, |mw| mw as f32 / 1000.0),
        })
    }

    /// Lets go of the NVIDIA driver so the GPU can sleep or be powered off.
    pub fn release_gpu(&mut self) {
        self.nvml = None;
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
    fn cpu_load_comes_from_idle_time() {
        assert_eq!(busy((100, 1000), (150, 1200)), 75.0);
        assert_eq!(busy((5, 5), (5, 5)), 0.0);
    }
}
