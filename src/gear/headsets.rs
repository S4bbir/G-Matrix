//! ASUS headsets and earbuds.
use super::{BANDS, Charge, Driver, Form, Gear, Glow, Kind, Light, Reading, Saved, Uses, What, link::Manner, link::Port, setting};
use crate::hid;
use std::time::Duration;

#[derive(Clone, Copy, PartialEq)]
enum Style {
    Usual,
    SpeedNova,
    Clavis,
    /// Its light can only be set, not read.
    CetraRgb,
    /// Two light controllers that are written directly.
    DeltaS,
    None,
}
#[derive(Clone, Copy, PartialEq)]
enum Noise {
    None,
    Switch,
    Levels,
    /// Done by a chip in the cable.
    Chip,
    StrixGo,
}

#[derive(Clone, Copy)]
pub(super) struct Model {
    pub product: u16,
    pub name: &'static str,
    page: u16,
    report: u8,
    style: Style,
    glows: &'static [Glow],
    battery: bool,
    power: bool,
    prompt: bool,
    /// The highest value of a band, if it has an equalizer.
    gain: Option<u8>,
    sidetone: Option<i32>,
    noise: Noise,
    microphone: bool,
    /// Noise cancelling and Dirac.
    anc: bool,
}

const FIVE: &[Glow] = &[Glow::Static, Glow::Breathing, Glow::Strobing, Glow::ColorCycle, Glow::Rainbow, Glow::Off];
const FOUR: &[Glow] = &[Glow::Static, Glow::Breathing, Glow::Strobing, Glow::ColorCycle, Glow::Off];

const DELTA_2: Model = Model {
    product: 0x1AFA,
    name: "ROG Delta II",
    page: 0xFF00,
    report: 0xCC,
    style: Style::Usual,
    glows: FIVE,
    battery: true,
    power: true,
    prompt: true,
    gain: Some(100),
    sidetone: Some(20),
    noise: Noise::Levels,
    microphone: false,
    anc: false,
};
const WIRED: Model = Model { battery: false, power: false, prompt: false, gain: None, sidetone: None, noise: Noise::Chip, ..DELTA_2 };

pub(super) static MODELS: &[Model] = &[
    DELTA_2,
    Model { product: 0x1D41, name: "ROG Delta II KJP", ..DELTA_2 },
    Model { product: PELTA, name: "ROG Pelta", glows: FOUR, gain: Some(24), sidetone: Some(100), noise: Noise::Switch, ..DELTA_2 },
    Model { product: 0x1AD3, name: "ROG Cetra SpeedNova", style: Style::SpeedNova, glows: FOUR, power: false, sidetone: None, noise: Noise::None, anc: true, ..DELTA_2 },
    Model {
        product: 0x1965,
        name: "ROG Cetra RGB",
        page: 0xFF53,
        style: Style::CetraRgb,
        glows: &[Glow::Static, Glow::Breathing, Glow::ColorCycle, Glow::Off],
        noise: Noise::None,
        ..WIRED
    },
    Model {
        product: 0x195B,
        name: "ROG Clavis",
        style: Style::Clavis,
        glows: &[Glow::Static, Glow::Breathing, Glow::Strobing, Glow::ColorCycle, Glow::Mqa, Glow::Off],
        microphone: true,
        ..WIRED
    },
    Model { product: 0x1943, name: "ROG Delta S", style: Style::DeltaS, ..WIRED },
    Model { product: STRIX_GO, name: "ROG Strix Go 2.4", report: 0xFF, style: Style::None, glows: &[], battery: true, power: true, noise: Noise::StrixGo, ..WIRED },
];
const PELTA: u16 = 0x1B84;
const STRIX_GO: u16 = 0x18D6;

type Preset = (&'static str, [u8; BANDS]);
const PRESETS: &[Preset] = &[
    ("Default", [50; BANDS]),
    ("Classic", [50, 50, 100, 100, 50, 50, 50, 50, 66, 66]),
    ("Hip hop", [50, 50, 90, 58, 40, 40, 50, 50, 82, 82]),
    ("Jazz", [50, 50, 50, 74, 74, 74, 50, 66, 82, 82]),
    ("Metal", [50, 50, 50, 50, 50, 50, 74, 50, 74, 58]),
    ("Rock", [50, 50, 66, 74, 40, 40, 50, 50, 82, 82]),
    ("Techno", [50, 50, 82, 40, 40, 32, 50, 50, 90, 90]),
    ("Vocal", [50, 50, 66, 58, 50, 50, 50, 50, 32, 8]),
];
const PELTA_PRESETS: &[Preset] = &[
    ("Default", [12; BANDS]),
    ("Classic", [12, 12, 16, 16, 12, 12, 12, 12, 14, 14]),
    ("Hip hop", [11, 16, 17, 13, 12, 12, 12, 12, 16, 16]),
    ("Jazz", [12, 12, 12, 15, 15, 15, 12, 14, 16, 16]),
    ("Metal", [10, 12, 12, 12, 12, 12, 15, 12, 15, 13]),
    ("Rock", [11, 13, 14, 15, 11, 11, 12, 12, 16, 16]),
    ("Techno", [10, 13, 16, 11, 11, 10, 12, 12, 16, 16]),
    ("Vocal", [10, 12, 14, 13, 12, 12, 12, 12, 10, 7]),
    ("Communication", [2, 10, 10, 11, 13, 14, 14, 13, 8, 9]),
    ("Immersive", [14, 14, 15, 14, 12, 13, 13, 14, 13, 13]),
    ("Movie", [15, 16, 15, 13, 11, 14, 14, 14, 11, 11]),
    ("Music", [14, 14, 14, 12, 11, 12, 13, 14, 14, 13]),
    ("CS2", [12, 12, 12, 15, 12, 13, 14, 18, 13, 13]),
    ("FPS", [0, 8, 10, 9, 12, 13, 15, 15, 10, 10]),
];
fn presets(product: u16) -> &'static [Preset] {
    if product == PELTA { PELTA_PRESETS } else { PRESETS }
}
const CUSTOM: i32 = -1;

/// The bands of a preset; none for "Custom".
pub(super) fn preset(gear: &Gear, number: i32) -> Vec<u8> {
    presets(gear.product).get(number as usize).map_or(vec![], |(_, gains)| gains.to_vec())
}
pub(super) fn preset_in_use(gear: &Gear) -> i32 {
    let gains: Vec<i32> = (0..BANDS).filter_map(|i| gear.get(What::Band(i as u8))).collect();
    presets(gear.product).iter().position(|(_, p)| p.iter().map(|g| *g as i32).eq(gains.iter().copied())).map_or(CUSTOM, |i| i as i32)
}

pub(super) struct Headset {
    pub model: Model,
    /// The light was turned off, which some models do apart from the effect.
    dark: bool,
    /// Whether it speaks when the battery is low. Kept as it is.
    speaks: u8,
}

impl Headset {
    pub fn new(model: Model) -> Self {
        Self { model, dark: false, speaks: 1 }
    }
    pub fn manner(&self) -> Manner {
        Manner { features: self.model.product == STRIX_GO, ..Manner::HEADSET }
    }
    pub fn interface<'a>(&self, devices: &'a [hid::Info]) -> Option<&'a hid::Info> {
        let m = &self.model;
        let mut mine = devices.iter().filter(|d| d.product == m.product);
        match m.style {
            Style::None => mine.find(|d| d.feature_len >= 64),
            Style::CetraRgb => mine.find(|d| d.usage_page == m.page && d.output_len >= 32),
            _ => mine.find(|d| d.usage_page == m.page && d.output_len >= 64),
        }
    }

    fn ask(&self, port: &dyn Port, rest: &[u8]) -> Option<Vec<u8>> {
        port.ask(&[&[self.model.report], rest].concat(), 3).filter(|a| a[5..7] != [0xFF, 0xAA])
    }
    fn send(&self, port: &dyn Port, rest: &[u8]) -> bool {
        self.ask(port, rest).is_some()
    }
    /// The command `41`, for sound.
    fn sound(&self, port: &dyn Port, number: u8, bytes: &[u8]) -> bool {
        self.send(port, &[&[0x41, number, 0, 0], bytes].concat())
    }

    fn code(glow: Glow) -> u8 {
        match glow {
            Glow::Breathing => 2,
            Glow::Strobing => 3,
            Glow::ColorCycle => 4,
            Glow::Rainbow => 5,
            Glow::Mqa => 6,
            _ => 1,
        }
    }
    fn uses(glow: Glow) -> Uses {
        Uses { colors: matches!(glow, Glow::Static | Glow::Breathing | Glow::Strobing) as usize, ..Default::default() }
    }

    fn read_light(&mut self, port: &dyn Port, saved: &Saved) -> Light {
        let mut light = saved.light.unwrap_or_default();
        let places = match self.model.style {
            Style::Usual => (5, 7),
            Style::SpeedNova => (6, 7),
            Style::Clavis => (5, 10),
            // These cannot tell.
            Style::CetraRgb | Style::DeltaS | Style::None => return light,
        };
        if let Some(a) = self.ask(port, &[0x12, 0x03]) {
            light.glow = self.model.glows.iter().copied().find(|g| Self::code(*g) == a[places.0] && *g != Glow::Off).unwrap_or_default();
            light.colors[0] = [a[places.1], a[places.1 + 1], a[places.1 + 2]];
            light.brightness = if self.model.style == Style::Usual { a[6].min(100) } else { 100 };
        }
        self.dark = self.ask(port, &[0x12, 0x13]).is_some_and(|a| a[5] == 0);
        if self.dark {
            light.glow = Glow::Off;
        }
        light
    }

    /// Writes to one of the Delta S's light controllers.
    fn register(&self, port: &dyn Port, controller: u8, register: u8, data: &[u8]) -> bool {
        self.send(port, &[&[0x80, 0x00, controller, 0x00, 0x01, register, data.len() as u8], data].concat())
    }
    fn delta_s(&self, port: &dyn Port, glow: Glow, color: Option<[u8; 3]>) -> bool {
        const CONTROLLERS: [u8; 2] = [0xCC, 0xCE];
        let hold = |on: bool| self.send(port, &[0x60, 0x10, 0, 0, !on as u8]);
        let mut done = hold(true);
        if let Some([r, g, b]) = color {
            let mut leds = vec![0x18];
            (0..8).for_each(|_| leds.extend([r, b, g]));
            for c in CONTROLLERS {
                done &= self.register(port, c, 0x00, &[0x81, 0x60]);
                done &= self.register(port, c, 0x03, &leds);
            }
            hold(false);
            hold(true);
        }
        let mut config = [0u8; 17];
        (config[0], config[2], config[16]) = (0x10, Self::code(glow), 1);
        for c in CONTROLLERS {
            done &= self.register(port, c, 0x00, &[0x80, 0x20]);
            done &= self.register(port, c, 0x03, &config);
        }
        for commit in [0x55, 0xAA] {
            for c in CONTROLLERS {
                done &= self.register(port, c, 0x00, &[0x80, 0xA0]);
                done &= self.register(port, c, 0x01, &[commit]);
            }
            if !cfg!(test) {
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        // Always let go of the lights again.
        hold(false) && done
    }
    /// Sets the noise chip in the cable of the Clavis and Delta S.
    fn chip(&self, port: &dyn Port, number: u8, value: u8) -> bool {
        const HEAD: [u8; 8] = [0x80, 0x00, 0xBA, 0x00, 0x04, 0x2A, 0x0C, 0x20];
        let parts: [&[u8]; 3] = [&[0x10, 0x04, value], &[0x0C, 0x04, number, 0x00, 0x00, 0x21], &[0x08, 0x04, 0x01]];
        let done = parts.iter().all(|p| self.send(port, &[&HEAD[..], p].concat()));
        self.send(port, &[0x80, 0x01, 0xBA, 0x00, 0x04, 0x2A, 0x0C, 0x20, 0x08, 0x04]);
        done
    }
}

impl Driver for Headset {
    fn describe(&self) -> Gear {
        let m = &self.model;
        let mut settings = vec![];
        let mut add = |on: bool, what, value, form| {
            if on {
                settings.push(setting(what, value, form));
            }
        };
        let range = |max| Form::Range { min: 0, max, step: 1, unit: "" };
        if let Some(gain) = m.gain {
            let names = [(CUSTOM, "Custom".to_string())].into_iter().chain(presets(m.product).iter().enumerate().map(|(i, p)| (i as i32, p.0.into())));
            add(true, What::Equalizer, 0, Form::Switch);
            add(true, What::Preset, CUSTOM, Form::Choice(names.collect()));
            (0..BANDS as u8).for_each(|i| add(true, What::Band(i), gain as i32 / 2, range(gain as i32)));
        }
        add(m.anc, What::Anc, 0, Form::list(&["Off", "On", "Ambient"]));
        add(m.anc, What::AncAdaptive, 0, Form::Switch);
        add(m.anc, What::AncLevel, 0, Form::list(&["Auto", "Low", "Medium", "High"]));
        add(m.anc, What::Dirac, 0, Form::Switch);
        if let Some(max) = m.sidetone {
            add(true, What::Sidetone, 0, Form::Switch);
            add(true, What::SidetoneLevel, 0, range(max));
        }
        add(m.noise != Noise::None, What::Noise, 0, Form::Switch);
        add(matches!(m.noise, Noise::Levels | Noise::Chip), What::NoiseLevel, 0, Form::list(&["Low", "Medium", "High"]));
        add(m.microphone, What::Microphone, 0, Form::list(&["Boom", "Inline", "External"]));
        let voices = [(1, "English"), (2, "Chinese"), (0, "Prompt sound")].map(|(v, n)| (v, n.to_string())).to_vec();
        add(m.prompt, What::Prompt, 1, Form::Choice(voices));
        let last = if m.product == STRIX_GO { 30 } else { 0 };
        let times = [2, 3, 5, 10, 15, last].map(|t| (t, if t == 0 { "Never".into() } else { format!("{t} minutes") }));
        add(m.power, What::PowerOff, 10, Form::Choice(times.to_vec()));
        add(m.power && m.product != STRIX_GO, What::LowBattery, 20, Form::Range { min: 0, max: 100, step: 1, unit: "%" });
        Gear {
            product: m.product,
            kind: Kind::Headset,
            name: m.name.into(),
            settings,
            lights: if m.glows.is_empty() { vec![] } else { vec![Light::default()] },
            glows: m.glows.iter().map(|g| (*g, Self::uses(*g))).collect(),
            brightness_step: (m.style == Style::Usual) as u8,
            ..Default::default()
        }
    }

    fn poll(&mut self, port: &dyn Port, gear: &mut Gear) -> bool {
        let was = gear.ready;
        gear.ready = true;
        if self.model.battery {
            gear.charge = if self.model.product == STRIX_GO {
                self.ask_strix_go(port).map(|a| {
                    let millivolts = u16::from_le_bytes([a[11], a[12]]);
                    let percent = match millivolts {
                        4100.. => 100,
                        3800.. => 75,
                        3700.. => 50,
                        3500.. => 25,
                        _ => 10,
                    };
                    Charge { percent, charging: a[9] == 0x0A, parts: None }
                })
            } else {
                self.ask(port, &[0x12, 0x07]).filter(|a| a[6] <= 100).map(|a| {
                    let buds = self.model.style == Style::SpeedNova;
                    let charging = self.ask(port, &[0x12, 0x08]).is_some_and(|c| if buds { c[5] & 3 != 0 } else { c[5] == 1 });
                    if !buds {
                        self.speaks = a[8];
                        return Charge { percent: a[6], charging, parts: None };
                    }
                    Charge { percent: a[6].min(a[7]), charging, parts: Some([a[6], a[7], a[8]]) }
                })
            };
            gear.ready = gear.charge.is_some();
        }
        gear.ready && !was
    }

    fn read(&mut self, port: &dyn Port, gear: &mut Gear, saved: &Saved) {
        let m = self.model;
        let mut r = Reading::of(self.describe());
        if m.gain.is_some() && let Some(a) = self.ask(port, &[0x12, 0x21]) {
            r.put(What::Equalizer, (a[5] == 1) as i32);
            (0..BANDS).for_each(|i| r.put(What::Band(i as u8), a[6 + i] as i32));
            r.put(What::Preset, CUSTOM);
        }
        if m.sidetone.is_some()
            && let Some(on) = self.ask(port, &[0x12, 0x24])
            && let Some(level) = self.ask(port, &[0x12, 0x19])
        {
            r.put(What::Sidetone, (on[5] == 1) as i32);
            r.put(What::SidetoneLevel, level[5] as i32);
        }
        if matches!(m.noise, Noise::Levels | Noise::Switch) {
            if let Some(a) = self.ask(port, &[0x41, 0x20]) {
                r.put(What::Noise, (a[5] == 1) as i32);
                r.put(What::NoiseLevel, a[6].min(2) as i32);
            }
        } else {
            r.recall(What::Noise, saved);
            r.recall(What::NoiseLevel, saved);
        }
        [What::Microphone, What::Anc, What::AncAdaptive, What::AncLevel, What::Dirac].into_iter().for_each(|w| r.recall(w, saved));
        if m.prompt && let Some(a) = self.ask(port, &[0x12, 0x28]) {
            r.put(What::Prompt, a[5] as i32);
        }
        if m.product == STRIX_GO {
            if let Some(a) = self.ask_strix_go(port) {
                r.put(What::PowerOff, u16::from_le_bytes([a[21], a[22]]) as i32 / 60);
            }
        } else if m.power && let Some(a) = self.ask(port, &[0x12, 0x07]) {
            r.put(What::PowerOff, a[5] as i32);
            r.put(What::LowBattery, a[7] as i32);
        }
        gear.settings = r.done();
        gear.put(What::Preset, preset_in_use(gear));
        if !gear.lights.is_empty() {
            gear.lights[0] = self.read_light(port, saved);
        }
    }

    fn set(&mut self, port: &dyn Port, gear: &Gear, what: What) -> bool {
        let Some(v) = gear.get(what) else { return false };
        let get = |w| gear.get(w).unwrap_or(0) as u8;
        let b = v as u8;
        match what {
            What::Equalizer => self.sound(port, 0x03, &[b]),
            What::Preset => {
                let gains = preset(gear, v);
                if gains.is_empty() {
                    return true;
                }
                let on = self.sound(port, 0x03, &[1]);
                if !cfg!(test) {
                    std::thread::sleep(Duration::from_millis(100));
                }
                on && self.sound(port, 0x04, &gains) && gains.iter().enumerate().all(|(i, g)| self.sound(port, 0x06, &[i as u8, *g]))
            }
            What::Band(i) => self.sound(port, 0x03, &[1]) && self.sound(port, 0x06, &[i, b]),
            What::Sidetone | What::SidetoneLevel => {
                self.sound(port, 0x11, &[get(What::Sidetone)]) && self.send(port, &[0x61, 0x11, 0, 0, get(What::SidetoneLevel)])
            }
            What::Noise | What::NoiseLevel => {
                let (on, level) = (get(What::Noise), get(What::NoiseLevel));
                match self.model.noise {
                    Noise::StrixGo => port.ask(&[0xFF, 0x08, 0x00, 0xFF, 0x04, 0x12, 0xF1, 0x03, 0x52, 0x0C + on], 1).is_some(),
                    Noise::Chip => self.chip(port, 0x00, on) && (on == 0 || self.chip(port, 0x14, level + 1)),
                    Noise::Switch => self.sound(port, 0x02, &[on]),
                    _ => self.sound(port, 0x02, &[on]) && self.sound(port, 0x10, &[level]),
                }
            }
            What::Microphone => self.chip(port, 0x0C, b),
            What::Prompt => self.sound(port, 0x0A, &[b]),
            What::Dirac => self.sound(port, 0x05, &[b]),
            What::Anc | What::AncAdaptive | What::AncLevel => {
                let level = || self.sound(port, 0x0D, &[get(What::AncAdaptive)]) && self.sound(port, 0x0C, &[get(What::AncLevel)]);
                match what {
                    What::Anc => self.sound(port, 0x08, &[b]) && (b != 1 || level()),
                    _ => level(),
                }
            }
            What::PowerOff if self.model.product == STRIX_GO => {
                let [low, high] = (v as u16 * 60).to_le_bytes();
                port.ask(&[0xFF, 0x0A, 0x00, 0xFF, 0x04, 0x12, 0xF1, 0x05, 0x52, 0x0B, low, high], 1).is_some()
            }
            What::PowerOff | What::LowBattery => {
                self.send(port, &[0x51, 0x37, 0, 0, get(What::PowerOff), get(What::LowBattery), self.speaks])
            }
            _ => false,
        }
    }

    fn light(&mut self, port: &dyn Port, _: &Gear, _: Option<usize>, light: &Light) -> bool {
        let off = light.glow == Glow::Off;
        let mode = Self::code(light.glow);
        let animated = matches!(light.glow, Glow::Breathing | Glow::ColorCycle) as u8;
        let colored = Self::uses(light.glow).colors > 0;
        let [r, g, b] = if off { [0; 3] } else { light.colors[0] };
        let head = [0x51, 0x28, 0, 0];
        match self.model.style {
            Style::Usual | Style::SpeedNova => {
                if off {
                    self.dark = self.send(port, &[0x51, 0x10, 0, 0, 0]);
                    return self.dark;
                }
                if self.dark && self.send(port, &[0x51, 0x10, 0, 0, 1]) {
                    self.dark = false;
                }
                if self.model.style == Style::Usual {
                    return self.send(port, &[&head[..], &[mode, light.brightness.min(100), r, g, b]].concat());
                }
                self.send(port, &[&head[..], &[1, mode, r, g, b]].concat()) && self.send(port, &[0x50, 0x55])
            }
            Style::Clavis => {
                // It takes a new color only after black.
                let steps: &[[u8; 3]] = if off { &[[0; 3]] } else { &[[0; 3], [r, g, b]] };
                steps.iter().all(|c| self.send(port, &[&head[..], &[mode, animated, 4, 0, 0], c].concat()) && self.send(port, &[0x50, 0x55]))
            }
            Style::CetraRgb => {
                let [r, g, b] = if colored { [r, g, b] } else { [0; 3] };
                port.tell(&[self.model.report, 0x51, 0x28, 0, 0, mode, animated, 0, 0xFF, 0, r, g, b]) && port.tell(&[self.model.report, 0x50, 0x55])
            }
            Style::DeltaS => {
                let color = colored || off;
                self.delta_s(port, light.glow, color.then_some([0; 3])) && self.delta_s(port, light.glow, color.then_some([r, g, b]))
            }
            Style::None => false,
        }
    }
}

impl Headset {
    fn ask_strix_go(&self, port: &dyn Port) -> Option<Vec<u8>> {
        port.ask(&[0xFF, 0x08, 0x00, 0xFD, 0x04, 0x12, 0xF1, 0x03, 0x52, 0x01], 1).filter(|a| a[1] == 0x1B)
    }
}

#[cfg(test)]
mod tests {
    use super::{super::link::fake::Fake, *};

    fn headset(product: u16) -> Headset {
        Headset::new(*MODELS.iter().find(|m| m.product == product).unwrap())
    }

    #[test]
    fn reads_and_sets_the_delta_ii() {
        let gains = PRESETS[3].1;
        let bands: Vec<(usize, u8)> = [(5, 1)].into_iter().chain(gains.iter().enumerate().map(|(i, g)| (6 + i, *g))).collect();
        let port = Fake::default()
            .with(&[0xCC, 0x12, 0x07], &[(5, 5), (6, 64), (7, 15), (8, 0)])
            .with(&[0xCC, 0x12, 0x08], &[(5, 1)])
            .with(&[0xCC, 0x12, 0x03], &[(5, 2), (6, 80), (7, 1), (8, 2), (9, 3)])
            .with(&[0xCC, 0x12, 0x13], &[(5, 0)])
            .with(&[0xCC, 0x12, 0x21], &bands)
            .with(&[0xCC, 0x12, 0x24], &[(5, 1)])
            .with(&[0xCC, 0x12, 0x19], &[(5, 12)])
            .with(&[0xCC, 0x12, 0x28], &[(5, 2)]);
        let mut h = headset(0x1AFA);
        let mut gear = h.describe();
        assert!(h.poll(&port, &mut gear) && gear.ready);
        assert_eq!(gear.charge, Some(Charge { percent: 64, charging: true, parts: None }));
        h.read(&port, &mut gear, &Saved::default());
        let get = |w| gear.get(w).unwrap();
        assert_eq!((get(What::Equalizer), get(What::Preset), get(What::Band(3))), (1, 3, 74));
        assert_eq!((get(What::Sidetone), get(What::SidetoneLevel), get(What::Prompt)), (1, 12, 2));
        assert_eq!((get(What::PowerOff), get(What::LowBattery)), (5, 15));
        assert_eq!((gear.lights[0].glow, gear.lights[0].brightness, gear.lights[0].colors[0]), (Glow::Off, 80, [1, 2, 3]));
        port.changes();
        assert!(gear.change(What::Band(9), 60) && h.set(&port, &gear, What::Band(9)));
        assert_eq!(gear.get(What::Preset), Some(CUSTOM), "it is no preset any more");
        assert_eq!(port.changes()[1], [0xCC, 0x41, 0x06, 0, 0, 9, 60]);
        gear.change(What::PowerOff, 0);
        h.set(&port, &gear, What::PowerOff);
        assert_eq!(port.changes(), [[0xCC, 0x51, 0x37, 0, 0, 0, 15, 0]], "the voice stays off");
        let light = Light { colors: [[9, 8, 7], [0; 3], [0; 3]], brightness: 50, ..Default::default() };
        h.light(&port, &gear, None, &light);
        assert_eq!(port.changes(), [vec![0xCC, 0x51, 0x10, 0, 0, 1], vec![0xCC, 0x51, 0x28, 0, 0, 1, 50, 9, 8, 7]], "it is turned on first");
        h.light(&port, &gear, None, &light);
        assert_eq!(port.changes().len(), 1);
        gear.change(What::Preset, 7);
        assert_eq!(gear.get(What::Band(9)), Some(8));
        assert!(h.set(&port, &gear, What::Preset));
        assert_eq!(port.changes().len(), 12);
    }

    #[test]
    fn other_models_have_their_own_packets() {
        let port = Fake::default();
        let light = Light { glow: Glow::Breathing, colors: [[1, 2, 3], [0; 3], [0; 3]], ..Default::default() };
        let sent = |product: u16, light: &Light| {
            let mut h = headset(product);
            let gear = h.describe();
            assert!(h.light(&port, &gear, None, light));
            port.changes()
        };
        let save = vec![0xCC, 0x50, 0x55];
        assert_eq!(sent(0x1AD3, &light), [vec![0xCC, 0x51, 0x28, 0, 0, 1, 2, 1, 2, 3], save.clone()]);
        assert_eq!(sent(0x1965, &light), [vec![0xCC, 0x51, 0x28, 0, 0, 2, 1, 0, 0xFF, 0, 1, 2, 3], save.clone()]);
        assert_eq!(sent(0x195B, &light)[2], [0xCC, 0x51, 0x28, 0, 0, 2, 1, 4, 0, 0, 1, 2, 3]);
        let delta = sent(0x1943, &light);
        assert_eq!(delta.last().unwrap(), &[0xCC, 0x60, 0x10, 0, 0, 1], "the lights are let go");
        assert!(delta.iter().any(|p| p.len() == 33 && p[9..12] == [1, 3, 2]), "red, blue, green");

        // Strix Go 2.4 has no light and other questions.
        let mut h = headset(STRIX_GO);
        let mut gear = h.describe();
        assert!(gear.lights.is_empty() && h.manner().features);
        gear.change(What::PowerOff, 15);
        h.set(&port, &gear, What::PowerOff);
        assert_eq!(port.changes()[0][9..], [0x0B, 0x84, 0x03]);
        gear.change(What::Noise, 1);
        h.set(&port, &gear, What::Noise);
        assert_eq!(port.changes()[0][9], 0x0D);
    }

    #[test]
    fn every_model_takes_all_it_lists() {
        for (i, model) in MODELS.iter().enumerate() {
            assert!(MODELS[..i].iter().all(|m| m.product != model.product));
            let mut h = Headset::new(*model);
            let port = Fake::default().with(&[0xCC, 0x12], &[(5, 1), (6, 50)]);
            let mut gear = h.describe();
            let all = gear.settings.len();
            if model.product != STRIX_GO {
                assert!(h.poll(&port, &mut gear), "{}", model.name);
                h.read(&port, &mut gear, &Saved::default());
                assert_eq!(gear.settings.len(), all, "{}", model.name);
            }
            for s in gear.settings.clone() {
                assert!(h.set(&port, &gear, s.what), "{} {:?}", model.name, s.what);
            }
            for (glow, _) in gear.glows.clone() {
                assert!(h.light(&port, &gear, None, &Light { glow, ..Default::default() }), "{} {glow:?}", model.name);
            }
        }
    }
}
