//! Performance modes and fan curves.
use crate::{Result, acpi::{Acpi, id}};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Mode {
    Silent,
    Balanced,
    Turbo,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Silent, Mode::Balanced, Mode::Turbo];
    pub fn name(self) -> &'static str {
        match self {
            Mode::Silent => "Silent",
            Mode::Balanced => "Performance",
            Mode::Turbo => "Turbo",
        }
    }
    pub fn about(self) -> &'static str {
        match self {
            Mode::Silent => "Lower power, quieter fans",
            Mode::Balanced => "Everyday use and most games",
            Mode::Turbo => "Highest power, louder fans",
        }
    }
    pub fn code(self) -> u32 {
        match self {
            Mode::Balanced => 0,
            Mode::Turbo => 1,
            Mode::Silent => 2,
        }
    }
    pub fn from_code(code: u16) -> Option<Self> {
        Self::ALL.into_iter().find(|m| m.code() == code as u32)
    }
    /// Factory curves are numbered differently from the modes themselves.
    fn factory_index(self) -> u32 {
        match self {
            Mode::Balanced => 0,
            Mode::Silent => 1,
            Mode::Turbo => 2,
        }
    }
    pub fn next(self) -> Self {
        match self {
            Mode::Silent => Mode::Balanced,
            Mode::Balanced => Mode::Turbo,
            Mode::Turbo => Mode::Silent,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Fan {
    Cpu,
    Gpu,
    Mid,
}

impl Fan {
    pub const ALL: [Fan; 3] = [Fan::Cpu, Fan::Gpu, Fan::Mid];
    pub fn name(self) -> &'static str {
        match self {
            Fan::Cpu => "CPU fan",
            Fan::Gpu => "GPU fan",
            Fan::Mid => "Middle fan",
        }
    }
    fn speed_id(self) -> u32 {
        match self {
            Fan::Cpu => id::CPU_FAN,
            Fan::Gpu => id::GPU_FAN,
            Fan::Mid => id::MID_FAN,
        }
    }
    fn curve_id(self) -> u32 {
        match self {
            Fan::Cpu => id::CPU_CURVE,
            Fan::Gpu => id::GPU_CURVE,
            Fan::Mid => id::MID_CURVE,
        }
    }
}

/// Fan speed in RPM. The firmware reports hundreds.
pub fn speed(acpi: &dyn Acpi, fan: Fan) -> Option<u32> {
    acpi.value(fan.speed_id()).map(|v| v as u32 * 100)
}

/// Fan power (percent) at fixed temperatures, so every curve covers the whole range.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Curve(pub [u8; 8]);

pub const CURVE_TEMPS: [u8; 8] = [30, 40, 50, 60, 70, 80, 90, 100];
/// From this temperature up, a custom curve may not be quieter than ASUS's Silent curve.
pub const GUARD_FROM: u8 = 70;
const FALLBACK_FLOOR: u8 = 45;

impl Curve {
    /// Converts the firmware's layout: eight temperatures, then eight fan powers.
    pub fn from_firmware(raw: &[u8; 16]) -> Option<Self> {
        let (temps, powers) = raw.split_at(8);
        let sane = temps.windows(2).all(|w| w[0] <= w[1])
            && (1..=110).contains(&temps[0])
            && temps[7] <= 110
            && powers.iter().all(|p| *p <= 100)
            && powers[7] > 0;
        sane.then(|| Self(CURVE_TEMPS.map(|t| interpolate(temps, powers, t))))
    }

    pub fn to_firmware(self) -> [u8; 16] {
        let mut raw = [0; 16];
        raw[..8].copy_from_slice(&CURVE_TEMPS);
        raw[8..].copy_from_slice(&self.0);
        raw
    }

    /// Makes a curve safe: never above 100 %, never falling as it gets hotter,
    /// and never below `floor` once the laptop is hot.
    pub fn made_safe(self, floor: Option<Curve>) -> Self {
        let mut out = self.0;
        let mut previous = 0;
        for (i, power) in out.iter_mut().enumerate() {
            if CURVE_TEMPS[i] >= GUARD_FROM {
                *power = (*power).max(floor.map_or(FALLBACK_FLOOR, |f| f.0[i]));
            }
            *power = (*power).max(previous).min(100);
            previous = *power;
        }
        Self(out)
    }
}

fn interpolate(temps: &[u8], powers: &[u8], t: u8) -> u8 {
    if t <= temps[0] {
        return powers[0];
    }
    for i in 1..temps.len() {
        if t <= temps[i] && temps[i] > temps[i - 1] {
            let span = (temps[i] - temps[i - 1]) as f32;
            let part = (t - temps[i - 1]) as f32 / span;
            return (powers[i - 1] as f32 + (powers[i] as f32 - powers[i - 1] as f32) * part).round() as u8;
        }
    }
    powers[temps.len() - 1]
}

pub fn factory_curve(acpi: &dyn Acpi, fan: Fan, mode: Mode) -> Option<Curve> {
    Curve::from_firmware(&acpi.read(fan.curve_id(), mode.factory_index()).ok()?)
}

/// Applies a curve after making it safe, and returns what was really sent.
pub fn apply_curve(acpi: &dyn Acpi, fan: Fan, curve: Curve) -> Result<Curve> {
    let safe = curve.made_safe(factory_curve(acpi, fan, Mode::Silent));
    acpi.write(fan.curve_id(), &safe.to_firmware())?;
    Ok(safe)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Read from a G614PH: the CPU fan's Silent curve.
    const SILENT: [u8; 16] = [0x28, 0x3a, 0x3c, 0x3c, 0x46, 0x46, 0x46, 0x46, 0x0c, 0x10, 0x15, 0x15, 0x1b, 0x1b, 0x22, 0x2f];

    #[test]
    fn reads_factory_curve() {
        let curve = Curve::from_firmware(&SILENT).unwrap();
        assert_eq!(curve.0[0], 12);
        assert_eq!(curve.0[1], 12);
        assert_eq!(curve.0[7], 47);
        assert!(Curve::from_firmware(&[0; 16]).is_none());
    }

    #[test]
    fn fans_cannot_be_turned_off_when_hot() {
        let floor = Curve::from_firmware(&SILENT);
        let safe = Curve([0; 8]).made_safe(floor);
        assert_eq!(&safe.0[..4], &[0; 4]);
        for i in 4..8 {
            assert!(safe.0[i] >= floor.unwrap().0[i]);
        }
        assert!(Curve([0; 8]).made_safe(None).0[7] >= FALLBACK_FLOOR);
    }

    #[test]
    fn curves_never_fall_or_exceed_full_power() {
        let safe = Curve([90, 10, 200, 0, 0, 0, 0, 0]).made_safe(None).0;
        assert!(safe.windows(2).all(|w| w[0] <= w[1]));
        assert!(safe.iter().all(|p| *p <= 100));
    }

    #[test]
    fn mode_codes_round_trip() {
        for mode in Mode::ALL {
            assert_eq!(Mode::from_code(mode.code() as u16), Some(mode));
        }
        assert_eq!(Mode::from_code(3), None);
    }
}
