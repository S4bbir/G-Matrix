//! ASUS mice, keyboards, headsets and mouse mats.
//!
//! What each model has and how it is asked follows the public source of G-Helper (GPL-3.0).
//! Every device lists its own settings, so the window can draw any of them the same way.
mod headsets;
mod hub;
mod keyboards;
mod link;
mod mice;

pub use hub::{Hub, Order};

use crate::aura::{Effect, Lighting, Speed};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Mouse,
    Keyboard,
    Headset,
    /// Only has a light.
    Mat,
}

/// A light effect of an accessory.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Glow {
    #[default]
    Static,
    Breathing,
    ColorCycle,
    Rainbow,
    React,
    Comet,
    Battery,
    Strobing,
    Ripple,
    Starry,
    Quicksand,
    Current,
    Rain,
    Mqa,
    Off,
}
impl Glow {
    pub fn name(self) -> &'static str {
        match self {
            Glow::Static => "Static",
            Glow::Breathing => "Breathing",
            Glow::ColorCycle => "Color Cycle",
            Glow::Rainbow => "Rainbow",
            Glow::React => "Reactive",
            Glow::Comet => "Comet",
            Glow::Battery => "Battery",
            Glow::Strobing => "Strobing",
            Glow::Ripple => "Ripple",
            Glow::Starry => "Starry Night",
            Glow::Quicksand => "Quicksand",
            Glow::Current => "Current",
            Glow::Rain => "Rain Drop",
            Glow::Mqa => "MQA Indicator",
            Glow::Off => "Off",
        }
    }
    /// The laptop's effect that looks most like it.
    pub fn like(self) -> Effect {
        match self {
            Glow::Breathing => Effect::Breathing,
            Glow::ColorCycle => Effect::ColorCycle,
            Glow::Rainbow | Glow::Quicksand => Effect::Rainbow,
            Glow::Strobing => Effect::Strobe,
            Glow::Starry | Glow::Rain => Effect::Starry,
            Glow::Battery => Effect::BatteryLevel,
            Glow::Off => Effect::Dark,
            _ => Effect::Static,
        }
    }
}

/// What can be chosen for an effect.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Uses {
    pub colors: usize,
    pub speed: bool,
    pub direction: bool,
    pub random: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Light {
    pub glow: Glow,
    pub colors: [[u8; 3]; 3],
    /// Percent.
    pub brightness: u8,
    pub speed: Speed,
    pub reverse: bool,
    pub random: bool,
}
impl Default for Light {
    fn default() -> Self {
        Self { glow: Glow::Static, colors: [[255, 0, 0], [0; 3], [0; 3]], brightness: 100, speed: Speed::Medium, reverse: false, random: false }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Charge {
    pub percent: u8,
    pub charging: bool,
    /// Left, right and case, for earbuds.
    pub parts: Option<[u8; 3]>,
}

/// A setting an accessory can have. The number is a stage or band, from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum What {
    Profile,
    Stage,
    Stages,
    Dpi(u8),
    StageColor(u8),
    Rate,
    LiftOff,
    Debounce,
    Snapping,
    Tuning,
    Acceleration,
    Deceleration,
    MotionSync,
    ZoneMode,
    ZoneDpi,
    ZoneRate,
    PowerOff,
    LowBattery,
    Screen,
    ScreenBrightness,
    Animation,
    Anc,
    AncAdaptive,
    AncLevel,
    Sidetone,
    SidetoneLevel,
    Noise,
    NoiseLevel,
    Microphone,
    Prompt,
    Dirac,
    Equalizer,
    Preset,
    Band(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Performance,
    Sound,
    Screen,
    Power,
}
impl Group {
    pub const ALL: [(Group, &'static str); 4] =
        [(Group::Performance, "Performance"), (Group::Sound, "Sound"), (Group::Screen, "Screen"), (Group::Power, "Power")];
}

pub const BANDS: usize = 10;

impl What {
    pub fn group(self) -> Group {
        use What::*;
        match self {
            PowerOff | LowBattery => Group::Power,
            Screen | ScreenBrightness | Animation => Group::Screen,
            Anc | AncAdaptive | AncLevel | Sidetone | SidetoneLevel | Noise | NoiseLevel | Microphone | Prompt | Dirac | Equalizer | Preset | Band(_) => Group::Sound,
            _ => Group::Performance,
        }
    }
    pub fn name(self) -> String {
        use What::*;
        let name = match self {
            Dpi(i) => return format!("DPI stage {}", i + 1),
            StageColor(i) => return format!("Color of stage {}", i + 1),
            Band(i) => return format!("Band {} of {BANDS}", i + 1),
            Profile => "Profile",
            Stage => "DPI stage in use",
            Stages => "Number of DPI stages",
            Rate => "Polling rate",
            LiftOff => "Lift-off distance",
            Debounce => "Button response time",
            Snapping => "Angle snapping",
            Tuning => "Angle tuning",
            Acceleration => "Acceleration",
            Deceleration => "Deceleration",
            MotionSync => "Motion sync",
            ZoneMode => "Zone mode",
            ZoneDpi => "Zone mode DPI",
            ZoneRate => "Zone mode polling rate",
            PowerOff => "Turn off when unused",
            LowBattery => "Low battery warning",
            Screen => "Built-in screen",
            ScreenBrightness => "Screen brightness",
            Animation => "Screen animation",
            Anc => "Noise cancelling",
            AncAdaptive => "Adaptive noise cancelling",
            AncLevel => "Noise cancelling strength",
            Sidetone => "Sidetone",
            SidetoneLevel => "Sidetone volume",
            Noise => "Microphone noise reduction",
            NoiseLevel => "Noise reduction strength",
            Microphone => "Microphone type",
            Prompt => "Voice messages",
            Dirac => "Dirac sound",
            Equalizer => "Equalizer",
            Preset => "Equalizer preset",
        };
        name.into()
    }
    pub fn about(self) -> &'static str {
        match self {
            What::Rate => "How often the mouse reports its position",
            What::LiftOff => "Changing it also resets the surface calibration",
            What::Debounce => "Raise it if single clicks count as double clicks",
            What::Snapping => "Straightens your movements",
            What::Tuning => "Turns the sensor to match how you hold the mouse",
            What::MotionSync => "Times the sensor with the reports",
            What::ZoneMode => "Uses its own DPI and polling rate",
            What::Sidetone => "Hear your own voice",
            What::Preset => "Sets all bands below",
            _ => "",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Form {
    Switch,
    Choice(Vec<(i32, String)>),
    Range { min: i32, max: i32, step: i32, unit: &'static str },
    /// Red, green and blue in one number.
    Color,
}
impl Form {
    fn list(names: &[&str]) -> Self {
        Form::Choice(names.iter().enumerate().map(|(i, n)| (i as i32, n.to_string())).collect())
    }
    /// The nearest value it allows.
    pub fn fit(&self, value: i32) -> Option<i32> {
        match self {
            Form::Switch => Some((value != 0) as i32),
            Form::Choice(items) => items.iter().any(|(v, _)| *v == value).then_some(value),
            Form::Range { min, max, step, .. } => Some(min + (value.clamp(*min, *max) - min) / step * step),
            Form::Color => Some(value & 0xFF_FFFF),
        }
    }
}

pub fn pack([r, g, b]: [u8; 3]) -> i32 {
    i32::from_be_bytes([0, r, g, b])
}
pub fn unpack(value: i32) -> [u8; 3] {
    let [_, r, g, b] = value.to_be_bytes();
    [r, g, b]
}

#[derive(Clone, Debug, PartialEq)]
pub struct Setting {
    pub what: What,
    pub value: i32,
    pub form: Form,
}

/// What GMatrix remembers for a device, because many cannot tell all of it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Saved {
    pub light: Option<Light>,
    pub values: Vec<(What, i32)>,
    /// Follow the light of the laptop.
    pub synced: bool,
}
impl Saved {
    fn value(&self, what: What) -> Option<i32> {
        self.values.iter().find(|(w, _)| *w == what).map(|(_, v)| *v)
    }
    pub fn keep(&mut self, what: What, value: i32) {
        self.values.retain(|(w, _)| *w != what);
        self.values.push((what, value));
    }
}

/// A connected accessory.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gear {
    /// Different for each one that is connected.
    pub id: String,
    /// The same whenever this model is connected; settings are saved under it.
    pub model: String,
    /// Its USB number, or that of its receiver.
    pub product: u16,
    pub kind: Kind,
    pub name: String,
    /// It answers. A wireless one can be asleep while its receiver is there.
    pub ready: bool,
    pub charge: Option<Charge>,
    /// The parts that light up. One or none means there is nothing to choose.
    pub zones: Vec<&'static str>,
    /// One for each zone, or a single one. Empty without a light.
    pub lights: Vec<Light>,
    pub glows: Vec<(Glow, Uses)>,
    /// Single zones can show every effect, not only the simple ones.
    pub free_zones: bool,
    /// Percent between brightness levels; 0 if it cannot be changed.
    pub brightness_step: u8,
    pub settings: Vec<Setting>,
}

impl Gear {
    pub fn get(&self, what: What) -> Option<i32> {
        self.settings.iter().find(|s| s.what == what).map(|s| s.value)
    }
    fn on(&self, what: What) -> u8 {
        (self.get(what) == Some(1)) as u8
    }
    fn put(&mut self, what: What, value: i32) {
        if let Some(s) = self.settings.iter_mut().find(|s| s.what == what)
            && let Some(value) = s.form.fit(value)
        {
            s.value = value;
        }
    }
    /// Shows a change before the device has confirmed it. False if it has no such setting or value.
    pub fn change(&mut self, what: What, value: i32) -> bool {
        let Some(value) = self.settings.iter().find(|s| s.what == what).and_then(|s| s.form.fit(value)) else { return false };
        self.put(what, value);
        if what == What::Preset {
            for (i, gain) in headsets::preset(self, value).into_iter().enumerate() {
                self.put(What::Band(i as u8), gain as i32);
            }
        }
        if let What::Band(_) = what {
            self.put(What::Preset, headsets::preset_in_use(self));
        }
        if matches!(what, What::Preset | What::Band(_)) {
            self.put(What::Equalizer, 1);
        }
        true
    }
    pub fn glows(&self, zone: Option<usize>) -> Vec<(Glow, Uses)> {
        let simple = |g: Glow| matches!(g, Glow::Static | Glow::Breathing | Glow::ColorCycle | Glow::React);
        self.glows.iter().copied().filter(|(g, _)| zone.is_none() || self.free_zones || simple(*g)).collect()
    }
    pub fn uses(&self, glow: Glow) -> Uses {
        self.glows.iter().find(|(g, _)| *g == glow).map(|(_, u)| *u).unwrap_or_default()
    }
    pub fn relight(&mut self, zone: Option<usize>, light: Light) {
        match zone.and_then(|z| self.lights.get_mut(z)) {
            Some(one) => *one = light,
            None => self.lights.iter_mut().for_each(|l| *l = light),
        }
    }
    /// The nearest it can come to the light of the laptop.
    pub fn follow(&self, laptop: &Lighting) -> Option<Light> {
        let mut light = *self.lights.first()?;
        let has = |g: Glow| self.glows.iter().any(|(have, _)| *have == g);
        let first = |wanted: &[Glow]| wanted.iter().copied().find(|g| has(*g)).unwrap_or(Glow::Static);
        if laptop.effect == Effect::Dark || laptop.brightness == 0 {
            if has(Glow::Off) {
                light.glow = Glow::Off;
            } else {
                light.brightness = 0;
            }
            return Some(light);
        }
        if light.brightness == 0 {
            light.brightness = 100;
        }
        light.glow = match laptop.effect {
            Effect::Breathing => first(&[Glow::Breathing]),
            Effect::ColorCycle => first(&[Glow::ColorCycle]),
            Effect::Rainbow => first(&[Glow::Rainbow, Glow::ColorCycle]),
            Effect::Strobe => first(&[Glow::Strobing]),
            Effect::Starry => first(&[Glow::Starry]),
            _ => Glow::Static,
        };
        (light.colors[0], light.colors[1]) = (laptop.colors[0], laptop.colors[1]);
        (light.speed, light.random) = (laptop.speed, false);
        Some(light)
    }
}

/// Collects what a device told, so that only settings it answered for are shown.
struct Reading {
    settings: Vec<Setting>,
    seen: Vec<What>,
}
impl Reading {
    fn of(gear: Gear) -> Self {
        Self { settings: gear.settings, seen: vec![] }
    }
    fn put(&mut self, what: What, value: i32) {
        if let Some(s) = self.settings.iter_mut().find(|s| s.what == what) {
            // A value nobody knows is shown as it is, so that it is not lost by changing something else.
            if let Form::Choice(items) = &mut s.form
                && !items.iter().any(|(v, _)| *v == value)
            {
                items.push((value, format!("Other ({value})")));
            }
            s.value = s.form.fit(value).unwrap_or(s.value);
            self.seen.push(what);
        }
    }
    /// For settings a device cannot tell: what was chosen last, or the usual value.
    fn recall(&mut self, what: What, saved: &Saved) {
        if let Some(usual) = self.settings.iter().find(|s| s.what == what).map(|s| s.value) {
            self.put(what, saved.value(what).unwrap_or(usual));
        }
    }
    fn done(mut self) -> Vec<Setting> {
        self.settings.retain(|s| self.seen.contains(&s.what));
        self.settings
    }
}
fn setting(what: What, value: i32, form: Form) -> Setting {
    Setting { what, value, form }
}
/// The times after which a mouse or keyboard turns off, by the number it uses for them.
fn power_off() -> Setting {
    let times = [(0, "1 minute"), (1, "2 minutes"), (2, "3 minutes"), (3, "5 minutes"), (4, "10 minutes"), (255, "Never")];
    setting(What::PowerOff, 255, Form::Choice(times.map(|(v, n)| (v, n.to_string())).to_vec()))
}

/// How one model is asked and set. `gear` already holds the new values when something is set.
trait Driver: Send {
    /// What the model has, before anything was read.
    fn describe(&self) -> Gear;
    /// Reads all settings. The device has answered `poll` before.
    fn read(&mut self, port: &dyn link::Port, gear: &mut Gear, saved: &Saved);
    /// Reads what changes on its own. Sets `ready`, and returns whether to read everything again.
    fn poll(&mut self, port: &dyn link::Port, gear: &mut Gear) -> bool;
    fn set(&mut self, port: &dyn link::Port, gear: &Gear, what: What) -> bool;
    fn light(&mut self, port: &dyn link::Port, gear: &Gear, zone: Option<usize>, light: &Light) -> bool;
}

/// A device as it looks when it is connected, for tests of the window.
#[doc(hidden)]
pub fn example(name: &str) -> Gear {
    let mouse = mice::MODELS.iter().find(|m| m.name == name).map(|m| mice::Mouse::new(*m, false).describe());
    let keyboard = || keyboards::MODELS.iter().find(|m| m.name == name).map(|m| keyboards::Keyboard { model: *m }.describe());
    let headset = || headsets::MODELS.iter().find(|m| m.name == name).map(|m| headsets::Headset::new(*m).describe());
    let mut gear = mouse.or_else(keyboard).or_else(headset).expect("a known model");
    (gear.id, gear.model, gear.ready) = (name.into(), format!("{:04X}", gear.product), true);
    if gear.settings.iter().any(|s| s.what == What::PowerOff) {
        gear.charge = Some(Charge { percent: 72, charging: false, parts: None });
    }
    gear
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_stay_in_what_a_setting_allows() {
        let dpi = Form::Range { min: 100, max: 36_000, step: 50, unit: "" };
        assert_eq!((dpi.fit(1649), dpi.fit(5), dpi.fit(99_999)), (Some(1600), Some(100), Some(36_000)));
        assert_eq!(Form::list(&["Low", "High"]).fit(2), None);
        assert_eq!(Form::Switch.fit(7), Some(1));
        assert_eq!(unpack(pack([1, 200, 255])), [1, 200, 255]);
        assert_eq!(Form::Color.fit(pack([255, 0, 9])), Some(pack([255, 0, 9])));
    }

    #[test]
    fn follows_the_laptop_as_far_as_it_can() {
        let glows = [Glow::Static, Glow::Breathing, Glow::ColorCycle].map(|g| (g, Uses::default())).to_vec();
        let gear = Gear { lights: vec![Light { brightness: 0, ..Default::default() }], glows, ..Default::default() };
        let laptop = |effect| Lighting { effect, colors: [[1, 2, 3]; 4], brightness: 3, ..Default::default() };
        let light = gear.follow(&laptop(Effect::Rainbow)).unwrap();
        assert_eq!((light.glow, light.brightness, light.colors[0]), (Glow::ColorCycle, 100, [1, 2, 3]));
        assert_eq!(gear.follow(&laptop(Effect::Music)).unwrap().glow, Glow::Static);
        assert_eq!(gear.follow(&laptop(Effect::Dark)).unwrap().brightness, 0);
        assert!(Gear::default().follow(&laptop(Effect::Static)).is_none());
    }
}
