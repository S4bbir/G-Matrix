//! How ASUS laptop families differ, decided from the model name.
//!
//! Whether a feature exists is asked from the firmware wherever it can tell. The names here only
//! cover what it cannot: which control number a family uses, and known oddities. The lists follow
//! G-Helper, which many models have been tested with.
use crate::{fans::Mode, tuning::Limits};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Laptop {
    /// In capitals, as in "ASUS TUF GAMING A15 FA507NV".
    name: String,
    pub amd_cpu: bool,
}

/// The kinds of laptop there is a picture of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    Strix,
    Tuf,
    Zephyrus,
    /// The Flow tablet with its keyboard cover.
    Tablet,
    ProArt,
    Zenbook,
    Vivobook,
}

impl Laptop {
    pub fn new(model: &str, cpu: &str) -> Self {
        Self { name: model.to_uppercase(), amd_cpu: cpu.to_uppercase().contains("AMD") }
    }
    pub fn here() -> Self {
        Self::new(&crate::system::model(), &crate::system::cpu_name())
    }
    fn is(&self, parts: &[&str]) -> bool {
        parts.iter().any(|p| self.name.contains(p))
    }

    pub fn tuf(&self) -> bool {
        self.is(&["TUF", "TX GAMING", "TX AIR"])
    }
    pub fn strix(&self) -> bool {
        self.is(&["STRIX", "SCAR"])
    }
    pub fn proart(&self) -> bool {
        self.is(&["PROART"])
    }
    /// Zenbook, Vivobook, ExpertBook and ProArt share one set of control numbers.
    pub fn office(&self) -> bool {
        self.proart() || self.is(&["VIVOBOOK", "ZENBOOK", "EXPERTBOOK", " V16", "ASUSLAPTOP"])
    }
    pub fn family(&self) -> &'static str {
        match () {
            _ if self.tuf() => "TUF Gaming",
            _ if self.proart() => "ProArt",
            _ if self.office() => "Zenbook, Vivobook or ExpertBook",
            _ if self.is(&["ZEPHYRUS"]) => "ROG Zephyrus",
            _ if self.strix() => "ROG Strix",
            _ if self.is(&["FLOW"]) => "ROG Flow",
            _ if self.is(&["ROG"]) => "ROG",
            _ => "Other",
        }
    }

    /// The picture that comes closest to this laptop.
    pub fn look(&self) -> Look {
        match () {
            _ if self.tuf() => Look::Tuf,
            _ if self.proart() => Look::ProArt,
            _ if self.is(&["ZENBOOK"]) => Look::Zenbook,
            _ if self.is(&["FLOW Z", "GZ30"]) => Look::Tablet,
            _ if self.is(&["ZEPHYRUS", "FLOW"]) => Look::Zephyrus,
            _ if self.is(&["ROG"]) || self.strix() => Look::Strix,
            _ => Look::Vivobook,
        }
    }

    /// The keyboard light is set through the firmware, not only over USB.
    pub fn firmware_light(&self) -> bool {
        self.tuf() || self.office()
    }
    /// The keyboard light has a single color, driven by the red channel.
    pub fn white_light(&self) -> bool {
        self.is(&[
            "GA401", "FX517Z", "FX516P", "X13", "GZ301VIC", "FA617N", "FA617X", "GA502IU", "HN7306", "H760", "H740", "M6500X",
        ])
    }
    /// The firmware refuses to store the light states.
    pub fn keeps_no_light_states(&self) -> bool {
        self.is(&["FA401K"])
    }
    /// Fn lock is stored the other way round.
    pub fn inverted_fn_lock(&self) -> bool {
        self.tuf() || self.is(&["M140", "S550", "K650", "P540"])
    }
    /// Windows changes the brightness by itself when the key is pressed.
    pub fn own_brightness_keys(&self) -> bool {
        self.is(&["FA506IEB", "FA506IH", "FA506IC", "FA506II", "FX506LU", "FX506IC", "FX506LH", "FA506IV", "FA706IC", "FA706IH"])
    }
    /// The laptop sleeps by itself when the key is pressed.
    pub fn own_sleep_key(&self) -> bool {
        self.is(&["FX506"])
    }

    /// No graphics modes, whatever the firmware says.
    pub fn no_gpu_modes(&self) -> bool {
        self.is(&["UX540", "UX5606", "M560", "GZ302", "FA401EA", "HN7306EA"])
    }
    /// An integrated GPU only, so processor limits work the usual way.
    pub fn amd_igpu_only(&self) -> bool {
        self.is(&["GV301RA", "GV302XA", "GZ302", "FA401EA", "HN7306EA", "RC7"])
    }

    /// These turn a charge limit into 60, 80 or 100.
    pub fn charge_limit(&self, wanted: u8) -> u8 {
        let stepped = self.is(&["GU405", "GU606", "H760", "GA403", "GU605", "GA605", "GA503R"])
            || (self.tuf() && !self.is(&["FX507Z", "FA617", "FA607", "FX607"]));
        match wanted.clamp(40, 100) {
            v if !stepped => v,
            v if v > 85 => 100,
            v if v >= 80 => 80,
            v => v.max(60),
        }
    }

    /// Own power limits are kept only in the firmware's manual mode.
    pub fn needs_manual_mode(&self) -> bool {
        self.is(&["G733"])
    }
    /// Own power limits stay on until another mode was chosen for a moment.
    pub fn keeps_old_limits(&self) -> bool {
        self.is(&["GA403UI", "GA403UU", "GA403UV", "FA507XV"])
    }
    /// Own fan curves lower the power limits, so these must be set again.
    pub fn curves_lower_power(&self) -> bool {
        self.is(&["GU605M", "FX507", "FX517", "FX707"])
    }
    /// A mode other than `mode`, to pass through.
    pub fn detour(mode: Mode) -> Mode {
        if mode == Mode::Turbo { Mode::Balanced } else { Mode::Turbo }
    }

    /// The highest settings offered. Thin models get less than large ones.
    pub fn limits(&self) -> Limits {
        let usual = Limits::default();
        let total = match () {
            _ if self.is(&["RC7"]) => 50,
            _ if self.is(&["X13"]) => 75,
            _ if self.office() && !self.proart() => 80,
            _ if self.is(&["GA402X", "GA605", "GA403", "FA507N", "FA507X", "FA707N", "FA707X", "GZ302", "GU405", "GX651"]) => 90,
            _ if self.is(&["H7607"]) => 95,
            _ if self.is(&["FA401EA", "HN7306EA"]) => 115,
            _ => usual.boosted,
        };
        let gpu_boost = match () {
            _ if self.is(&["GZ301ZE"]) => 5,
            _ if self.is(&[
                "FX507ZC4", "GA403UM", "GA403UH", "GU605CP", "FX608J", "FX608L", "FA608U", "FA608P", "FA401K", "FA401UM", "FA401UH",
                "GA403GM", "GU405AM", "GU405AP", "GU606AM", "GU606AP",
            ]) => 15,
            _ if self.is(&["GU605", "GA605", "GU405"]) => 20,
            _ => usual.gpu_boost,
        };
        Limits { sustained: usual.sustained.min(total), boosted: usual.boosted.min(total), gpu_boost }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn laptop(model: &str) -> Laptop {
        Laptop::new(model, "AMD Ryzen 7")
    }

    #[test]
    fn every_model_gets_a_fitting_picture() {
        for (model, look) in [
            ("ROG Strix G16 G614PH", Look::Strix),
            ("ROG Strix SCAR 18 G834JY", Look::Strix),
            ("ASUS TUF Gaming A15 FA507NV", Look::Tuf),
            ("ROG Zephyrus G14 GA402XV", Look::Zephyrus),
            ("ROG Flow X13 GV302XA", Look::Zephyrus),
            ("ROG Flow Z13 GZ302EA", Look::Tablet),
            ("ProArt P16 H7606WV", Look::ProArt),
            ("ASUS Zenbook 14 UX3405MA", Look::Zenbook),
            ("VivoBook ASUSLaptop X515EA", Look::Vivobook),
            ("ASUS ExpertBook B9403CVA", Look::Vivobook),
        ] {
            assert_eq!(laptop(model).look(), look, "{model}");
        }
    }

    #[test]
    fn families_are_told_apart() {
        for (model, family, office, firmware_light) in [
            ("ASUS TUF Gaming A15 FA507NV", "TUF Gaming", false, true),
            ("ROG Strix G16 G614PH", "ROG Strix", false, false),
            ("ROG Zephyrus G14 GA402XV", "ROG Zephyrus", false, false),
            ("ROG Flow X13 GV302XV", "ROG Flow", false, false),
            ("ASUS Zenbook 14 UX3405MA", "Zenbook, Vivobook or ExpertBook", true, true),
            ("VivoBook ASUSLaptop X515EA", "Zenbook, Vivobook or ExpertBook", true, true),
            ("ProArt P16 H7606WV", "ProArt", true, true),
        ] {
            let l = laptop(model);
            assert_eq!((l.family(), l.office(), l.firmware_light()), (family, office, firmware_light), "{model}");
        }
    }

    #[test]
    fn charge_limits_follow_what_the_model_accepts() {
        let limits = |model: &str| [40, 60, 75, 80, 85, 90, 100].map(|v| laptop(model).charge_limit(v));
        assert_eq!(limits("ROG Strix G16 G614PH"), [40, 60, 75, 80, 85, 90, 100]);
        assert_eq!(limits("ASUS TUF Gaming A15 FA507NV"), [60, 60, 75, 80, 80, 100, 100]);
        assert_eq!(limits("ASUS TUF Gaming A16 FA617NS"), limits("ROG Strix G16 G614PH"));
    }

    #[test]
    fn thin_models_get_lower_limits() {
        assert_eq!(laptop("ROG Strix G16 G614PH").limits(), Limits::default());
        let thin = laptop("ROG Flow X13 GV302XV").limits();
        assert_eq!((thin.sustained, thin.boosted), (75, 75));
        assert_eq!(laptop("ROG Zephyrus G16 GU605MV").limits().gpu_boost, 20);
        assert_eq!(laptop("ROG Zephyrus G16 GU605CP").limits().gpu_boost, 15);
    }
}
