//! Graphics modes and the rules that stop a switch from blanking the screen.
use crate::{Result, acpi::{Acpi, id}};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuMode {
    /// NVIDIA GPU powered off.
    Eco,
    /// Both GPUs, screen on the integrated one.
    Standard,
    /// Screen wired straight to the NVIDIA GPU.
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
            GpuMode::Eco => "NVIDIA GPU off. Longest battery life.",
            GpuMode::Standard => "NVIDIA GPU starts when an app needs it.",
            GpuMode::Ultimate => "Screen runs on the NVIDIA GPU. Best frame rates.",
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
    let eco = acpi.value(id::GPU_ECO)?;
    Some(match (acpi.value(id::GPU_MUX), eco) {
        (Some(0), _) => GpuMode::Ultimate,
        (_, 1) => GpuMode::Eco,
        _ => GpuMode::Standard,
    })
}

pub struct Situation {
    pub mode: GpuMode,
    /// A switch was already made and is waiting for a restart.
    pub restart_pending: bool,
    /// Whether the built-in screen runs on the NVIDIA GPU right now. `None` if unknown.
    pub panel_on_nvidia: Option<bool>,
}

/// Decides what a switch takes, or explains why it is refused.
pub fn plan(now: &Situation, target: GpuMode) -> Result<Step> {
    if now.restart_pending {
        return Err("Restart the laptop first. A graphics change is already waiting for it.".into());
    }
    match (now.mode, target) {
        (a, b) if a == b => Ok(Step::Nothing),
        (GpuMode::Ultimate, GpuMode::Eco) => {
            Err("The screen is running on the NVIDIA GPU. Switch to Standard and restart, then choose Eco.".into())
        }
        (GpuMode::Eco, GpuMode::Ultimate) => Err("Turn the NVIDIA GPU back on with Standard first.".into()),
        (GpuMode::Standard, GpuMode::Eco) => match now.panel_on_nvidia {
            Some(false) => Ok(Step::SetEco(true)),
            Some(true) => Err("The screen is still running on the NVIDIA GPU. Restart the laptop, then choose Eco.".into()),
            None => Err("G-Matrix could not check which GPU runs the screen, so it left the NVIDIA GPU on.".into()),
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
    fn at(mode: GpuMode, restart_pending: bool, panel_on_nvidia: Option<bool>) -> Situation {
        Situation { mode, restart_pending, panel_on_nvidia }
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
    fn mux_changes_go_through_standard() {
        assert!(plan(&at(GpuMode::Eco, false, Some(false)), GpuMode::Ultimate).is_err());
        assert_eq!(
            plan(&at(GpuMode::Ultimate, false, Some(true)), GpuMode::Standard),
            Ok(Step::SetMux { ultimate: false })
        );
    }
}
