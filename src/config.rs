//! Saved settings.
use crate::{
    Result,
    aura::{Effect, Hotkey, Lighting},
    input::Macro,
    tuning::{self, FIRST_MANUAL, Profile},
    visual::Visual,
};
use serde::{Deserialize, Serialize};
use std::{fs, path::{Path, PathBuf}};

/// An app or game and what G-Matrix changes while it runs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Game {
    pub name: String,
    /// A program path or a store address such as `steam://rungameid/620`.
    pub launch: String,
    /// The game is running when a process lives at or below this path.
    pub path: PathBuf,
    /// Operating mode to use, by profile id.
    pub mode: Option<u32>,
    pub hz: Option<u32>,
    pub visual: Option<Visual>,
    pub effect: Option<Effect>,
    pub lock_windows_key: bool,
}
impl Game {
    pub fn has_profile(&self) -> bool {
        self.mode.is_some() || self.hz.is_some() || self.visual.is_some() || self.effect.is_some() || self.lock_windows_key
    }
}

/// What a key can do.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Action {
    Nothing,
    OpenApp,
    NextMode,
    NextEffect,
    NextVisual,
    MuteMicrophone,
    MuteSound,
    PlayPause,
    Screenshot,
    ScreenOff,
    LockPc,
    Touchpad,
    WindowsKeyLock,
    MaxRefreshRate,
    Overlay,
    Calculator,
    Macro(String),
    Program(PathBuf),
}
impl Action {
    pub const SIMPLE: [Action; 16] = [
        Action::Nothing,
        Action::OpenApp,
        Action::NextMode,
        Action::NextEffect,
        Action::NextVisual,
        Action::MuteMicrophone,
        Action::MuteSound,
        Action::PlayPause,
        Action::Screenshot,
        Action::ScreenOff,
        Action::LockPc,
        Action::Touchpad,
        Action::WindowsKeyLock,
        Action::MaxRefreshRate,
        Action::Overlay,
        Action::Calculator,
    ];
    pub fn name(&self) -> String {
        match self {
            Action::Nothing => "Do nothing",
            Action::OpenApp => "Open G-Matrix",
            Action::NextMode => "Next operating mode",
            Action::NextEffect => "Next keyboard effect",
            Action::NextVisual => "Next GameVisual preset",
            Action::MuteMicrophone => "Mute microphone",
            Action::MuteSound => "Mute sound",
            Action::PlayPause => "Play or pause",
            Action::Screenshot => "Screenshot",
            Action::ScreenOff => "Turn screen off",
            Action::LockPc => "Lock the PC",
            Action::Touchpad => "Touchpad on/off",
            Action::WindowsKeyLock => "Windows key on/off",
            Action::MaxRefreshRate => "60 Hz / highest refresh rate",
            Action::Overlay => "Real-time monitor on/off",
            Action::Calculator => "Calculator",
            Action::Macro(name) => return format!("Macro: {name}"),
            Action::Program(path) => {
                return format!("Open {}", path.file_stem().map(|s| s.to_string_lossy()).unwrap_or_default());
            }
        }
        .into()
    }
}

/// Keys the user can give another job, with their labels and usual job.
pub const KEYS: [(Hotkey, &str, Action); 7] = [
    (Hotkey::OpenApp, "ROG key", Action::OpenApp),
    (Hotkey::MuteMicrophone, "Microphone key", Action::MuteMicrophone),
    (Hotkey::NextEffect, "Fn + F4", Action::NextEffect),
    (Hotkey::NextMode, "Fn + F5", Action::NextMode),
    (Hotkey::FnC, "Fn + C", Action::Nothing),
    (Hotkey::FnV, "Fn + V", Action::NextVisual),
    (Hotkey::FnE, "Fn + E", Action::Nothing),
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub lighting: Lighting,
    pub profiles: Vec<Profile>,
    /// The operating mode last chosen here.
    pub active: Option<u32>,
    /// Boot time when that mode was set.
    pub active_boot: Option<u64>,
    pub plugged_in: Option<u32>,
    pub on_battery: Option<u32>,
    pub charge_limit: Option<u8>,
    /// Charge to 100% once, then return to the limit.
    pub charge_full_once: bool,
    pub games: Vec<Game>,
    pub macros: Vec<Macro>,
    pub keys: Vec<(Hotkey, Action)>,
    pub visual: Visual,
    pub restore_on_start: bool,
    pub special_keys: bool,
    pub close_to_tray: bool,
    pub lock_windows_key: bool,
    /// The last choice, for models that cannot tell it.
    pub fn_lock: Option<bool>,
    pub sync_power_mode: bool,
    /// Turn the dedicated GPU off on battery and on again when plugged in.
    pub gpu_optimized: bool,
    /// 60 Hz on battery, the highest rate when plugged in.
    pub panel_saver: bool,
    /// Seconds without input before the keyboard goes dark; 0 is never.
    pub light_timeout: u32,
    pub light_timeout_battery_only: bool,
    /// The lid action to return to when G-Matrix stops keeping the laptop awake.
    pub lid_before: Option<u32>,
    pub stopped_services: Vec<String>,
    /// Boot time at which a graphics switch was made that still needs a restart.
    pub gpu_switch_boot: Option<u64>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            lighting: Lighting::default(),
            profiles: Profile::built_in(),
            active: None,
            active_boot: None,
            plugged_in: None,
            on_battery: None,
            charge_limit: None,
            charge_full_once: false,
            games: Vec::new(),
            macros: Vec::new(),
            keys: Vec::new(),
            visual: Visual::Default,
            restore_on_start: false,
            special_keys: false,
            close_to_tray: true,
            lock_windows_key: false,
            fn_lock: None,
            sync_power_mode: true,
            gpu_optimized: false,
            panel_saver: false,
            light_timeout: 0,
            light_timeout_battery_only: true,
            lid_before: None,
            stopped_services: Vec::new(),
            gpu_switch_boot: None,
        }
    }
}

impl Config {
    pub fn profile(&self, id: u32) -> Option<&Profile> {
        self.profiles.iter().find(|p| p.id == id)
    }
    pub fn manuals(&self) -> impl Iterator<Item = &Profile> {
        self.profiles.iter().filter(|p| p.is_manual())
    }
    /// Adds a manual mode and returns its id.
    pub fn add_manual(&mut self) -> u32 {
        let id = self.profiles.iter().map(|p| p.id + 1).max().unwrap_or(0).max(FIRST_MANUAL);
        let mut profile = Profile::new(id, &format!("Manual mode {}", id - FIRST_MANUAL + 1), crate::fans::Mode::Turbo);
        profile.tuning = self.profile(tuning::TURBO).map(|p| p.tuning).unwrap_or_default();
        self.profiles.push(profile);
        id
    }
    pub fn action(&self, key: Hotkey) -> Action {
        let own = self.keys.iter().find(|(k, _)| *k == key).map(|(_, a)| a.clone());
        own.or_else(|| KEYS.iter().find(|(k, ..)| *k == key).map(|(.., a)| a.clone())).unwrap_or(Action::Nothing)
    }
    pub fn set_action(&mut self, key: Hotkey, action: Action) {
        self.keys.retain(|(k, _)| *k != key);
        self.keys.push((key, action));
    }
    /// The built-in modes must always exist, whatever the file says.
    fn repair(mut self) -> Self {
        for wanted in Profile::built_in() {
            if !self.profiles.iter().any(|p| p.id == wanted.id) && (!wanted.is_manual() || self.manuals().next().is_none()) {
                self.profiles.push(wanted);
            }
        }
        self.profiles.sort_by_key(|p| p.id);
        self
    }

    pub fn path() -> PathBuf {
        let base = std::env::var_os("GMATRIX_CONFIG_DIR").map(PathBuf::from).unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("G-Matrix")
        });
        base.join("config.json")
    }

    /// Loads settings. A damaged file is set aside, never overwritten.
    pub fn load(path: &Path) -> (Self, Option<String>) {
        let Ok(text) = fs::read_to_string(path) else { return (Self::default(), None) };
        match serde_json::from_str(&text) {
            Ok(config) => (Config::repair(config), None),
            Err(_) => {
                let aside = path.with_extension("damaged.json");
                let _ = fs::rename(path, &aside);
                (Self::default(), Some(format!("Your settings file was damaged. It was kept as {}.", aside.display())))
            }
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let write = || -> std::io::Result<()> {
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir)?;
            }
            let temp = path.with_extension("tmp");
            fs::write(&temp, serde_json::to_vec_pretty(self)?)?;
            fs::rename(temp, path)
        };
        write().map_err(|e| format!("Your settings could not be saved: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn temp(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("gmatrix-test-{}-{name}", std::process::id())).join("config.json")
    }

    #[test]
    fn settings_round_trip() {
        let path = temp("roundtrip");
        let mut config = Config { charge_limit: Some(80), ..Default::default() };
        config.profiles[2].tuning.cpu = Some([60, 80, 90]);
        config.set_action(Hotkey::FnC, Action::Macro("Hello".into()));
        assert_eq!(config.add_manual(), FIRST_MANUAL + 1);
        config.save(&path).unwrap();
        assert_eq!(Config::load(&path).0, config);
        assert_eq!(config.action(Hotkey::NextMode), Action::NextMode);
        fs::write(&path, r#"{"profiles":[]}"#).unwrap();
        assert_eq!(Config::load(&path).0.profiles, Profile::built_in());
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn damaged_settings_are_kept_aside() {
        let path = temp("damaged");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "{oops").unwrap();
        let (config, warning) = Config::load(&path);
        assert_eq!(config, Config::default());
        assert!(warning.is_some() && path.with_extension("damaged.json").exists());
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }
}
