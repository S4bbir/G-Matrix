//! Operating modes: the firmware's three plus the user's own, with power limits.
use crate::{Result, acpi::{Acpi, id}, fans::{self, Curve, Fan, Mode}, windows_power::PowerMode};
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

/// Allowed ranges. The laptop does not report its own, so these stay below what similar models use.
pub const SUSTAINED: RangeInclusive<u8> = 30..=90;
pub const BOOSTED: RangeInclusive<u8> = 30..=125;
pub const GPU_BOOST: RangeInclusive<u8> = 5..=25;
pub const GPU_TEMP: RangeInclusive<u8> = 75..=87;
pub const CORE_OFFSET: RangeInclusive<i32> = -200..=200;
pub const MEMORY_OFFSET: RangeInclusive<i32> = -400..=600;

pub const SILENT: u32 = 0;
pub const PERFORMANCE: u32 = 1;
pub const TURBO: u32 = 2;
/// Performance hardware settings, with Windows' own power mode left alone.
pub const WINDOWS: u32 = 3;
pub const FIRST_MANUAL: u32 = 10;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tuning {
    pub curves: [Option<Curve>; 3],
    /// Processor limits in watts: sustained, two minutes, ten seconds.
    pub cpu: Option<[u8; 3]>,
    pub gpu_boost: Option<u8>,
    pub gpu_temp: Option<u8>,
    pub core_offset: i32,
    pub memory_offset: i32,
    /// Windows' processor boost setting; `None` leaves it alone.
    pub cpu_boost: Option<u32>,
    pub power_mode: Option<PowerMode>,
}

impl Tuning {
    /// Keeps every value in range and the three processor limits in rising order.
    pub fn made_safe(mut self) -> Self {
        let fit = |v: u8, r: &RangeInclusive<u8>| v.clamp(*r.start(), *r.end());
        self.cpu = self.cpu.map(|[a, b, c]| {
            let a = fit(a, &SUSTAINED);
            let b = fit(b, &BOOSTED).max(a);
            [a, b, fit(c, &BOOSTED).max(b)]
        });
        self.gpu_boost = self.gpu_boost.map(|v| fit(v, &GPU_BOOST));
        self.gpu_temp = self.gpu_temp.map(|v| fit(v, &GPU_TEMP));
        self.core_offset = self.core_offset.clamp(*CORE_OFFSET.start(), *CORE_OFFSET.end());
        self.memory_offset = self.memory_offset.clamp(*MEMORY_OFFSET.start(), *MEMORY_OFFSET.end());
        self.cpu_boost = self.cpu_boost.map(|v| v.min(6));
        self
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub id: u32,
    pub name: String,
    pub base: Mode,
    #[serde(default)]
    pub tuning: Tuning,
}

impl Profile {
    pub fn new(id: u32, name: &str, base: Mode) -> Self {
        Self { id, name: name.into(), base, tuning: Tuning::default() }
    }
    pub fn is_manual(&self) -> bool {
        self.id >= FIRST_MANUAL
    }
    pub fn built_in() -> Vec<Self> {
        vec![
            Self::new(SILENT, "Silent", Mode::Silent),
            Self::new(PERFORMANCE, "Performance", Mode::Balanced),
            Self::new(TURBO, "Turbo", Mode::Turbo),
            Self::new(WINDOWS, "Windows", Mode::Balanced),
            Self::new(FIRST_MANUAL, "Manual mode 1", Mode::Turbo),
        ]
    }
}

/// Sends a profile to the firmware. Choosing the mode loads factory settings, so it goes first.
pub fn apply(acpi: &dyn Acpi, profile: &Profile) -> Result<()> {
    acpi.set(id::PERFORMANCE_MODE, profile.base.code())?;
    let tuning = profile.tuning.made_safe();
    for fan in Fan::ALL {
        let curve = tuning.curves[fan as usize].or_else(|| {
            // Firmware honours power limits only once fan curves were sent.
            tuning.cpu.and_then(|_| fans::factory_curve(acpi, fan, profile.base))
        });
        if let Some(curve) = curve {
            fans::apply_curve(acpi, fan, curve)?;
        }
    }
    let optional = |device: u32, value: Option<u8>| match value {
        Some(v) if acpi.value(device).is_some() => acpi.set(device, v as u32),
        _ => Ok(()),
    };
    if let Some([sustained, slow, fast]) = tuning.cpu {
        optional(id::CPU_SUSTAINED, Some(sustained))?;
        optional(id::CPU_SLOW, Some(slow))?;
        optional(id::CPU_FAST, Some(fast))?;
    }
    optional(id::GPU_BOOST, tuning.gpu_boost)?;
    optional(id::GPU_TEMP_TARGET, tuning.gpu_temp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_stay_in_range_and_in_order() {
        let t = Tuning { cpu: Some([255, 0, 40]), gpu_boost: Some(99), gpu_temp: Some(0), core_offset: 9000, ..Default::default() }.made_safe();
        assert_eq!(t.cpu, Some([90, 90, 90]));
        assert_eq!((t.gpu_boost, t.gpu_temp, t.core_offset), (Some(25), Some(75), 200));
        assert_eq!(Tuning::default().made_safe(), Tuning::default());
    }
}
