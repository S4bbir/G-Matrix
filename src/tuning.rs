//! Operating modes: the firmware's three plus the user's own, with power limits.
use crate::{Result, acpi::{Acpi, id}, fans::{self, Curve, Fan, Mode}, laptop::Laptop, windows_power::PowerMode};
use serde::{Deserialize, Serialize};
use std::ops::RangeInclusive;

/// Allowed ranges. The laptop does not report its own, so these stay below what similar models use.
pub const SUSTAINED: RangeInclusive<u8> = 30..=90;
pub const BOOSTED: RangeInclusive<u8> = 30..=125;
pub const GPU_BOOST: RangeInclusive<u8> = 5..=25;
pub const GPU_TEMP: RangeInclusive<u8> = 75..=87;
/// The highest values for one model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    pub sustained: u8,
    pub boosted: u8,
    pub gpu_boost: u8,
}
impl Default for Limits {
    fn default() -> Self {
        Self { sustained: *SUSTAINED.end(), boosted: *BOOSTED.end(), gpu_boost: *GPU_BOOST.end() }
    }
}
impl Limits {
    pub fn sustained(&self) -> RangeInclusive<u8> {
        *SUSTAINED.start()..=self.sustained
    }
    pub fn boosted(&self) -> RangeInclusive<u8> {
        *BOOSTED.start()..=self.boosted
    }
    pub fn gpu_boost(&self) -> RangeInclusive<u8> {
        // Never empty, even where only 5 W are allowed.
        *GPU_BOOST.start()..=self.gpu_boost.max(*GPU_BOOST.start())
    }
}

/// Which power limits a laptop takes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PowerControls {
    /// Sustained and two-minute limits.
    pub cpu: bool,
    /// The ten-second limit too.
    pub fast: bool,
    /// Only AMD parts: the first limit is for the processor, the second for processor and GPU together.
    pub shared: bool,
}
impl PowerControls {
    pub fn find(acpi: &dyn Acpi, laptop: &Laptop) -> Self {
        let has = |device| acpi.value(device).is_some();
        let shared = has(id::CPU_ONLY) && !has(id::GPU_BOOST) && !laptop.amd_igpu_only();
        Self { cpu: has(id::CPU_SLOW), shared, fast: has(id::CPU_FAST) && laptop.amd_cpu && !shared }
    }
}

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
    pub fn made_safe(mut self, limits: &Limits) -> Self {
        let fit = |v: u8, r: &RangeInclusive<u8>| v.clamp(*r.start(), *r.end());
        self.cpu = self.cpu.map(|[a, b, c]| {
            let a = fit(a, &limits.sustained());
            let b = fit(b, &limits.boosted()).max(a);
            [a, b, fit(c, &limits.boosted()).max(b)]
        });
        self.gpu_boost = self.gpu_boost.map(|v| fit(v, &limits.gpu_boost()));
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

/// Gives the firmware time to finish. Tests have no firmware to wait for.
fn wait(ms: u64) {
    if !cfg!(test) {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
}

/// Sends a profile to the firmware. Choosing the mode loads factory settings, so it goes first.
/// `before` is the profile in use until now. Once the mode is on, a part the laptop refuses is
/// returned as a sentence, not as an error.
pub fn apply(acpi: &dyn Acpi, laptop: &Laptop, before: Option<&Profile>, profile: &Profile) -> Result<Option<String>> {
    let tuning = profile.tuning.made_safe(&laptop.limits());
    let own_curves = tuning.curves.iter().any(Option::is_some);
    let had_limits = before.is_some_and(|b| b.base == profile.base && b.tuning.cpu.is_some());
    if laptop.keeps_old_limits() && had_limits && tuning.cpu.is_none() {
        acpi.set(id::PERFORMANCE_MODE, Laptop::detour(profile.base).code())?;
        wait(1500);
    }
    const MANUAL: u32 = 4;
    let mode = if laptop.needs_manual_mode() && tuning.cpu.is_some() { MANUAL } else { profile.base.code() };
    acpi.set(id::PERFORMANCE_MODE, mode)?;
    if own_curves || tuning.cpu.is_some() {
        wait(100);
    }
    let mut refused = None;
    for fan in Fan::ALL {
        if let Some(curve) = tuning.curves[fan as usize] {
            if fans::apply_curve(acpi, fan, curve).is_err() {
                refused = Some(format!("{} mode is on, but this laptop did not take your fan curve.", profile.name));
            }
        } else if tuning.cpu.is_some() {
            // Firmware honours power limits only once fan curves were sent.
            if let Some(curve) = fans::factory_curve(acpi, fan, profile.base) {
                let _ = fans::apply_curve(acpi, fan, curve);
            }
        }
    }
    if refused.is_some() {
        // Half a set of curves is worse than ASUS's own.
        acpi.set(id::PERFORMANCE_MODE, mode)?;
        wait(100);
    }
    let controls = PowerControls::find(acpi, laptop);
    let mut power = Ok(());
    let mut limit = |device: u32, watts: u8| {
        let sent = acpi.set(device, watts as u32);
        power = std::mem::replace(&mut power, Ok(())).and(sent);
    };
    match tuning.cpu {
        Some([sustained, slow, fast]) if controls.cpu => {
            wait(500);
            limit(id::CPU_SUSTAINED, if controls.shared { slow } else { sustained });
            limit(id::CPU_SLOW, slow);
            if controls.shared {
                limit(id::CPU_ONLY, sustained);
            }
            if controls.fast {
                limit(id::CPU_FAST, fast);
            }
        }
        None if own_curves && refused.is_none() && controls.cpu && laptop.curves_lower_power() => {
            wait(1000);
            limit(id::CPU_SLOW, 80);
            limit(id::CPU_SUSTAINED, 80);
        }
        _ => {}
    }
    for (device, value) in [(id::GPU_BOOST, tuning.gpu_boost), (id::GPU_TEMP_TARGET, tuning.gpu_temp)] {
        if let Some(v) = value.filter(|_| acpi.value(device).is_some()) {
            limit(device, v);
        }
    }
    let power = power.err().map(|_: String| format!("{} mode is on, but this laptop did not take all of your power limits.", profile.name));
    Ok(refused.or(power))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn limits_stay_in_range_and_in_order() {
        let t = Tuning { cpu: Some([255, 0, 40]), gpu_boost: Some(99), gpu_temp: Some(0), core_offset: 9000, ..Default::default() }.made_safe(&Limits::default());
        assert_eq!(t.cpu, Some([90, 90, 90]));
        assert_eq!((t.gpu_boost, t.gpu_temp, t.core_offset), (Some(25), Some(75), 200));
        assert_eq!(Tuning::default().made_safe(&Limits::default()), Tuning::default());
    }

    use crate::acpi::fake::Fake;
    fn sent(model: &str, cpu: &str, fake: &Fake, before: Option<&Profile>, tuning: Tuning) -> (Vec<(u32, u8)>, Option<String>) {
        let profile = Profile { tuning, ..Profile::new(TURBO, "Turbo", Mode::Turbo) };
        let note = apply(fake, &Laptop::new(model, cpu), before, &profile).unwrap();
        (fake.written().iter().map(|w| (w.0, w.1[0])).collect(), note)
    }
    const POWER: [(u32, u16); 3] = [(id::CPU_SLOW, 0), (id::CPU_FAST, 0), (id::GPU_BOOST, 0)];

    #[test]
    fn power_limits_follow_the_processor_and_model() {
        let own = Tuning { cpu: Some([60, 80, 90]), ..Default::default() };
        let (intel, _) = sent("ROG Strix SCAR 17 G733ZW", "Intel Core i9", &Fake::with(&POWER), None, own);
        assert_eq!(intel, [(id::PERFORMANCE_MODE, 4), (id::CPU_SUSTAINED, 60), (id::CPU_SLOW, 80)], "manual mode, and no ten-second limit");
        let all_amd = Fake::with(&[(id::CPU_SLOW, 0), (id::CPU_FAST, 0), (id::CPU_ONLY, 0)]);
        let (shared, _) = sent("ROG Strix G15 G513QY", "AMD Ryzen 9", &all_amd, None, own);
        assert_eq!(shared, [(id::PERFORMANCE_MODE, 1), (id::CPU_SUSTAINED, 80), (id::CPU_SLOW, 80), (id::CPU_ONLY, 60)]);
        let (thin, _) = sent("ROG Flow X13 GV302XV", "AMD Ryzen 9", &Fake::with(&POWER), None, own);
        assert_eq!(thin[1..], [(id::CPU_SUSTAINED, 60), (id::CPU_SLOW, 75), (id::CPU_FAST, 75)]);
        let (none, _) = sent("ASUS Zenbook 14 UX3405MA", "Intel", &Fake::default(), None, own);
        assert_eq!(none, [(id::PERFORMANCE_MODE, 1)], "nothing is sent to a laptop without limits");
    }

    #[test]
    fn known_oddities_are_handled() {
        let own = Profile { tuning: Tuning { cpu: Some([60, 80, 90]), ..Default::default() }, ..Profile::new(TURBO, "Turbo", Mode::Turbo) };
        let (reset, _) = sent("ASUS TUF Gaming A15 FA507XV", "AMD", &Fake::with(&POWER), Some(&own), Tuning::default());
        assert_eq!(reset, [(id::PERFORMANCE_MODE, 0), (id::PERFORMANCE_MODE, 1)]);
        let curves = Tuning { curves: [Some(Curve([50; 8])), None, None], ..Default::default() };
        let (power, _) = sent("ASUS TUF Gaming F15 FX507ZM", "Intel", &Fake::with(&POWER), None, curves);
        assert_eq!(power[2..], [(id::CPU_SLOW, 80), (id::CPU_SUSTAINED, 80)]);
    }

    #[test]
    fn a_refused_fan_curve_leaves_the_mode_on() {
        let fake = Fake { refuses: vec![id::CPU_CURVE, id::CPU_RANGE], ..Default::default() };
        let curves = Tuning { curves: [Some(Curve([50; 8])), None, None], ..Default::default() };
        let (writes, note) = sent("ASUS Vivobook S 14 S5406MA", "Intel", &fake, None, curves);
        assert_eq!(writes, [(id::PERFORMANCE_MODE, 1), (id::PERFORMANCE_MODE, 1)]);
        assert!(note.unwrap().contains("fan curve"));
    }
}
