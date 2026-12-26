//! Graphics modes and the rules that stop a switch from blanking the screen.
use crate::{Result, acpi::{Acpi, id}, laptop::Laptop};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuMode {
    /// Dedicated GPU powered off.
    Eco,
    /// Both GPUs, screen on the integrated one.
    Standard,
    /// Screen wired straight to the dedicated GPU.
    Ultimate,
}

impl GpuMode {
    pub const ALL: [GpuMode; 3] = [GpuMode::Eco, GpuMode::Standard, GpuMode::Ultimate];
    pub fn name(self) -> &'static str {
        match self {
            GpuMode::Eco => "Eco",
            GpuMode::Standard => "Standard",
            GpuMode::Ultimate => "Ultimate",
        }
    }
    pub fn about(self) -> &'static str {
        match self {
            GpuMode::Eco => "Dedicated GPU off. Longest battery life.",
            GpuMode::Standard => "The dedicated GPU starts when an app needs it.",
            GpuMode::Ultimate => "Screen runs on the dedicated GPU. Best frame rates.",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Nothing,
    SetEco(bool),
    /// Takes effect at the next restart.
    SetMux { ultimate: bool },
}

pub fn current(acpi: &dyn Acpi) -> Option<GpuMode> {
    match (acpi.value(id::GPU_MUX), acpi.value(id::GPU_ECO)) {
        (None, None) => None,
        (Some(0), _) => Some(GpuMode::Ultimate),
        (_, Some(1)) => Some(GpuMode::Eco),
        _ => Some(GpuMode::Standard),
    }
}

/// The modes this laptop can switch between.
pub fn choices(acpi: &dyn Acpi, laptop: &Laptop) -> Vec<GpuMode> {
    let (mux, eco) = (acpi.value(id::GPU_MUX).is_some(), acpi.value(id::GPU_ECO).is_some());
    if laptop.no_gpu_modes() || !(mux || eco) {
        return vec![];
    }
    let has = |m: &GpuMode| match m {
        GpuMode::Eco => eco,
        GpuMode::Standard => true,
        GpuMode::Ultimate => mux,
    };
    GpuMode::ALL.into_iter().filter(has).collect()
}

/// Whether an adapter name belongs to a dedicated GPU rather than one inside the processor.
pub fn is_dedicated(adapter: &str) -> bool {
    let name = adapter.to_ascii_uppercase();
    name.contains("NVIDIA") || (name.contains("RADEON") && name.contains(" RX ") && !name.contains("VEGA"))
}

pub struct Situation {
    pub mode: GpuMode,
    /// A switch was already made and is waiting for a restart.
    pub restart_pending: bool,
    /// Whether the built-in screen runs on the dedicated GPU right now. `None` if unknown.
    pub panel_on_dedicated: Option<bool>,
}

/// Decides what a switch takes, or explains why it is refused.
pub fn plan(now: &Situation, target: GpuMode) -> Result<Step> {
    if now.restart_pending {
        return Err("Restart the laptop first. A graphics change is already waiting for it.".into());
    }
    match (now.mode, target) {
        (a, b) if a == b => Ok(Step::Nothing),
        (GpuMode::Ultimate, GpuMode::Eco) => {
            Err("The screen is running on the dedicated GPU. Switch to Standard and restart, then choose Eco.".into())
        }
        (GpuMode::Eco, GpuMode::Ultimate) => Err("Turn the dedicated GPU back on with Standard first.".into()),
        (GpuMode::Standard, GpuMode::Eco) => match now.panel_on_dedicated {
            Some(false) => Ok(Step::SetEco(true)),
            Some(true) => Err("The screen is still running on the dedicated GPU. Restart the laptop, then choose Eco.".into()),
            None => Err("G-Matrix could not check which GPU runs the screen, so it left the dedicated GPU on.".into()),
        },
        (GpuMode::Eco, GpuMode::Standard) => Ok(Step::SetEco(false)),
        (GpuMode::Ultimate, GpuMode::Standard) => Ok(Step::SetMux { ultimate: false }),
        (GpuMode::Standard, GpuMode::Ultimate) => Ok(Step::SetMux { ultimate: true }),
        _ => Ok(Step::Nothing),
    }
}

pub fn run(acpi: &dyn Acpi, step: Step) -> Result<()> {
    match step {
        Step::Nothing => Ok(()),
        Step::SetEco(on) => acpi.set(id::GPU_ECO, on as u32),
        Step::SetMux { ultimate } => acpi.set(id::GPU_MUX, !ultimate as u32),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(mode: GpuMode, restart_pending: bool, panel_on_dedicated: Option<bool>) -> Situation {
        Situation { mode, restart_pending, panel_on_dedicated }
    }

    #[test]
    fn never_powers_off_the_gpu_that_drives_the_screen() {
        assert!(plan(&at(GpuMode::Ultimate, false, Some(true)), GpuMode::Eco).is_err());
        assert!(plan(&at(GpuMode::Standard, false, Some(true)), GpuMode::Eco).is_err());
        assert!(plan(&at(GpuMode::Standard, false, None), GpuMode::Eco).is_err());
        assert!(plan(&at(GpuMode::Standard, true, Some(false)), GpuMode::Eco).is_err());
        assert_eq!(plan(&at(GpuMode::Standard, false, Some(false)), GpuMode::Eco), Ok(Step::SetEco(true)));
    }

    #[test]
    fn only_modes_the_laptop_has_are_offered() {
        use crate::acpi::fake::Fake;
        use GpuMode::*;
        let laptop = Laptop::new("ASUS TUF Gaming F15 FX506HM", "Intel");
        let both = [(id::GPU_ECO, 0), (id::GPU_MUX, 1)];
        assert_eq!(choices(&Fake::with(&both), &laptop), [Eco, Standard, Ultimate]);
        assert_eq!(choices(&Fake::with(&both[..1]), &laptop), [Eco, Standard]);
        assert_eq!(choices(&Fake::with(&both[1..]), &laptop), [Standard, Ultimate]);
        assert_eq!(choices(&Fake::default(), &laptop), []);
        assert_eq!(choices(&Fake::with(&both), &Laptop::new("ROG Flow Z13 GZ302EA", "AMD")), []);
        assert_eq!(current(&Fake::with(&[(id::GPU_MUX, 0)])), Some(Ultimate));
    }

    #[test]
    fn amd_graphics_cards_are_recognised() {
        for name in ["NVIDIA GeForce RTX 5060 Laptop GPU", "AMD Radeon RX 7600S", "AMD Radeon(TM) RX 6500M"] {
            assert!(is_dedicated(name), "{name}");
        }
        for name in ["AMD Radeon(TM) Graphics", "AMD Radeon 780M Graphics", "AMD Radeon(TM) RX Vega 10 Graphics", "Intel(R) Iris(R) Xe Graphics"] {
            assert!(!is_dedicated(name), "{name}");
        }
    }

    #[test]
    fn mux_changes_go_through_standard() {
        assert!(plan(&at(GpuMode::Eco, false, Some(false)), GpuMode::Ultimate).is_err());
        assert_eq!(
            plan(&at(GpuMode::Ultimate, false, Some(true)), GpuMode::Standard),
            Ok(Step::SetMux { ultimate: false })
        );
    }
}
