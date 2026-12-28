//! ASUS desktop keyboards.
use super::{Charge, Driver, Form, Gear, Glow, Kind, Light, Reading, Saved, Uses, What, link::Port, power_off, setting};
use crate::aura::Speed;

#[derive(Clone, Copy)]
pub(super) struct Model {
    pub product: u16,
    /// `None`: the interface is found by trying.
    pub path: Option<&'static str>,
    pub report: u8,
    pub paired: bool,
    pub name: &'static str,
    /// Where the charge is in the answer.
    battery: Option<usize>,
    /// The Claymore II answers even when its battery part does not.
    always_ready: bool,
    /// Wave effects are sent in several parts.
    parts: bool,
    speeds: [u8; 3],
    k1: bool,
    /// A small screen next to the keys.
    screen: bool,
}

const BASE: Model = Model {
    product: 0,
    path: Some("mi_01"),
    report: 0,
    paired: false,
    name: "",
    battery: None,
    always_ready: false,
    parts: false,
    speeds: [255, 30, 10],
    k1: false,
    screen: false,
};
const AZOTH: Model = Model { product: 0x1A83, name: "ROG Azoth", battery: Some(6), parts: true, screen: true, ..BASE };
const SCOPE_96: Model = Model { product: 0x1AAE, name: "ROG Strix Scope II 96", battery: Some(6), parts: true, ..BASE };
const FALCHION: Model = Model { product: 0x193C, name: "ROG Falchion", battery: Some(11), ..BASE };
const FALCHION_RX: Model = Model { product: 0x1B04, path: None, name: "ROG Falchion RX", parts: true, ..FALCHION };
const TUF_K3: Model = Model { product: 0x194B, name: "TUF Gaming K3", speeds: SHORT, ..BASE };
const SHORT: [u8; 3] = [12, 8, 4];

const fn also(product: u16, name: &'static str, model: Model) -> Model {
    Model { product, name, ..model }
}
const fn paired(product: u16, name: &'static str, model: Model) -> Model {
    Model { product, name, path: Some("mi_02&col02"), report: 2, paired: true, ..model }
}
const fn cable(product: u16, name: &'static str, model: Model) -> Model {
    Model { product, name, battery: None, ..model }
}
const fn found(product: u16, name: &'static str) -> Model {
    Model { product, name, path: None, ..BASE }
}

pub(super) static MODELS: &[Model] = &[
    AZOTH,
    also(0x1A85, "ROG Azoth (Wireless)", AZOTH),
    also(0x1B3F, "ROG Azoth Extreme", AZOTH),
    also(0x1CEF, "ROG Azoth Extreme SE", AZOTH),
    also(0x1C24, "ROG Azoth X", AZOTH),
    also(0x1C25, "ROG Azoth X (Wireless)", AZOTH),
    paired(0x1A85, "ROG Azoth", AZOTH),
    paired(0x1B42, "ROG Azoth Extreme", AZOTH),
    paired(0x1CF1, "ROG Azoth Extreme SE", AZOTH),
    Model { battery: Some(6), always_ready: true, speeds: SHORT, ..found(0x196B, "ROG Claymore II") },
    FALCHION,
    also(0x193E, "ROG Falchion (Wireless)", FALCHION),
    FALCHION_RX,
    cable(0x1B7E, "ROG Falchion Ace HFX", FALCHION_RX),
    cable(0x1C7D, "ROG Falchion Ace 75 HE", FALCHION_RX),
    found(0x1A64, "ROG Falchion Ace"),
    paired(0x1B06, "ROG Falchion RX Low Profile", FALCHION_RX),
    found(0x1875, "ROG Strix Flare"),
    found(0x18AF, "ROG Strix Flare COD"),
    found(0x18CF, "ROG Strix Flare PNK LTD"),
    also(0x19FE, "ROG Strix Flare II", BASE),
    also(0x19FC, "ROG Strix Flare II Animate", BASE),
    cable(0x1AB3, "ROG Strix Scope II", SCOPE_96),
    cable(0x1AB5, "ROG Strix Scope II RX", SCOPE_96),
    SCOPE_96,
    also(0x1B78, "ROG Strix Scope II 96 RX", SCOPE_96),
    paired(0x1AB0, "ROG Strix Scope II 96", SCOPE_96),
    paired(0x1B7A, "ROG Strix Scope II 96 RX", SCOPE_96),
    Model { battery: Some(6), ..found(0x1A07, "ROG Strix Scope RX TKL") },
    found(0x1A05, "ROG Strix Scope RX TKL (Wired)"),
    found(0x1951, "ROG Strix Scope RX"),
    found(0x1A55, "ROG Strix Scope RX EVA Edition"),
    found(0x1B12, "ROG Strix Scope RX EVA-02 Edition"),
    Model { product: 0x1945, path: Some("mi_02"), name: "TUF Gaming K1", speeds: [0, 1, 2], k1: true, ..BASE },
    TUF_K3,
    also(0x1B30, "TUF Gaming K3 (Gen II)", TUF_K3),
    also(0x1C60, "TUF Gaming K3 (Gen II) Miku Edition", TUF_K3),
    also(0x1C5E, "TUF Gaming K3 (Gen II) Miku Edition", TUF_K3),
    also(0x1B3A, "ASUS TX 98", TUF_K3),
];

const PROFILES: u8 = 6;
const ANIMATIONS: i32 = 6;

/// The effects with their numbers and how many colors they take.
const GLOWS: [(Glow, u8, usize); 10] = [
    (Glow::Static, 0, 1),
    (Glow::Breathing, 1, 2),
    (Glow::ColorCycle, 2, 0),
    (Glow::React, 3, 2),
    (Glow::Rainbow, 4, 0),
    (Glow::Ripple, 5, 0),
    (Glow::Starry, 6, 3),
    (Glow::Quicksand, 7, 0),
    (Glow::Current, 8, 3),
    (Glow::Rain, 9, 3),
];

pub(super) struct Keyboard {
    pub model: Model,
}

/// Whether an interface of a keyboard answers the question for its profile.
pub(super) fn answers(port: &dyn Port, report: u8) -> bool {
    port.ask(&[report, 0x12, 0x00], 3).is_some_and(|a| a[1..3] == [0x12, 0x00] && a[5] != 0xFA)
}

impl Keyboard {
    fn packet(&self, rest: &[u8]) -> Vec<u8> {
        [&[self.model.report], rest].concat()
    }
    fn send(&self, port: &dyn Port, rest: &[u8]) -> bool {
        port.ask(&self.packet(rest), 3).is_some()
    }
    fn ask(&self, port: &dyn Port, rest: &[u8]) -> Option<Vec<u8>> {
        // Any answer comes through, so check that it is the right one.
        port.ask(&self.packet(rest), 3).filter(|a| a[1..3] == rest[..2])
    }
    fn profile(&self, port: &dyn Port) -> Option<(i32, u8)> {
        let a = self.ask(port, &[0x12, 0x00])?;
        // The first profile is told as the last number.
        (1..=PROFILES).contains(&a[11]).then(|| ((a[11] % PROFILES) as i32, a[10]))
    }
    fn light_packets(&self, light: &Light) -> Vec<Vec<u8>> {
        let m = &self.model;
        let number = GLOWS.iter().find(|(g, ..)| *g == light.glow).map_or(0, |(_, n, _)| *n);
        let speed = m.speeds[Speed::ALL.iter().position(|s| *s == light.speed).unwrap_or(1)];
        let level = light.brightness.min(100);
        let [one, two, three] = light.colors;
        let black = one == [0; 3];
        if m.k1 {
            if light.glow == Glow::Rainbow {
                let head = [0x51, 0x2C, 3, 0, speed, level, 0, 0];
                // Red, yellow, green and blue come after magenta.
                let first = [&head[..], &[0, 5, 255, 0, 255]].concat();
                let rest = [&head[..], &[0, 1, 255, 0, 0, 2, 255, 255, 0, 3, 0, 255, 0, 4, 0, 0, 255]].concat();
                return vec![first, rest];
            }
            return vec![[&[0x51, 0x2C, number, 0, speed, level, black as u8, 0], &one[..]].concat()];
        }
        let parts = match light.glow {
            Glow::Rainbow | Glow::Ripple => 2,
            Glow::Quicksand => 1,
            _ => 0,
        };
        if m.parts && parts > 0 {
            return (0..=parts)
                .rev()
                .map(|part| if part == parts { vec![0x51, 0x2C, number, part, speed, level, 1, 0, 2] } else { vec![0x51, 0x2C, number, part] })
                .collect();
        }
        if matches!(light.glow, Glow::Rainbow | Glow::Ripple) {
            return vec![vec![0x51, 0x2C, number, 0, speed, level, 1, 0, 2]];
        }
        let colors = GLOWS.iter().find(|(g, ..)| *g == light.glow).map_or(0, |(_, _, c)| *c);
        // 1 lets the keyboard choose colors, 16 uses the second one too.
        let kind = if black || colors == 0 { 1 } else if colors > 1 && two != [0; 3] { 16 } else { 0 };
        let one = if colors == 0 { [0; 3] } else { one };
        let mut bytes = [&[0x51, 0x2C, number, 0, speed, level, kind, 0, 2], &one[..], &two[..]].concat();
        if colors == 3 {
            bytes.extend(three);
        }
        vec![bytes]
    }
}

impl Driver for Keyboard {
    fn describe(&self) -> Gear {
        let m = &self.model;
        let profiles = (0..PROFILES as i32).map(|i| (i, if i == 0 { "Default".into() } else { format!("Profile {i}") })).collect();
        let mut settings = vec![setting(What::Profile, 0, Form::Choice(profiles))];
        if m.battery.is_some() {
            settings.push(power_off());
            settings.push(setting(What::LowBattery, 0, Form::Range { min: 0, max: 50, step: 10, unit: "%" }));
        }
        if m.screen {
            settings.push(setting(What::Screen, 1, Form::Switch));
            settings.push(setting(What::ScreenBrightness, 50, Form::Range { min: 0, max: 100, step: 1, unit: "%" }));
            settings.push(setting(What::Animation, 0, Form::Choice((0..ANIMATIONS).map(|i| (i, format!("Animation {}", i + 1))).collect())));
        }
        let glows = GLOWS.iter().filter(|(g, ..)| !m.k1 || matches!(g, Glow::Static | Glow::Breathing | Glow::ColorCycle | Glow::Rainbow));
        let colors = |c: usize| if m.k1 { c.min(1) } else { c };
        Gear {
            product: m.product,
            kind: Kind::Keyboard,
            name: m.name.into(),
            settings,
            lights: vec![Light::default()],
            glows: glows.map(|(g, _, c)| (*g, Uses { colors: colors(*c), speed: *g != Glow::Static, ..Default::default() })).collect(),
            brightness_step: 1,
            ..Default::default()
        }
    }

    fn poll(&mut self, port: &dyn Port, gear: &mut Gear) -> bool {
        let was = gear.ready;
        gear.ready = true;
        if let Some(at) = self.model.battery {
            let answer = self.ask(port, &[0x12, 0x01]);
            gear.charge = answer.map(|a| Charge { percent: a[at].min(100), charging: a[9] == 1, parts: None });
            gear.ready = gear.charge.is_some() || self.model.always_ready;
        }
        gear.ready && (!was || self.profile(port).is_some_and(|(p, _)| gear.get(What::Profile).is_some_and(|now| now != p)))
    }

    fn read(&mut self, port: &dyn Port, gear: &mut Gear, saved: &Saved) {
        let mut r = Reading::of(self.describe());
        gear.lights[0] = saved.light.unwrap_or_default();
        if let Some((profile, glow)) = self.profile(port) {
            r.put(What::Profile, profile);
            // It tells the effect, but not its colors.
            if let Some((glow, ..)) = GLOWS.iter().find(|(_, n, _)| *n == glow) {
                gear.lights[0].glow = *glow;
            }
        }
        if self.model.battery.is_some() && let Some(a) = self.ask(port, &[0x12, 0x01]) {
            r.put(What::PowerOff, a[7] as i32);
            r.recall(What::LowBattery, saved);
        }
        if self.model.screen {
            r.recall(What::Screen, saved);
            r.recall(What::ScreenBrightness, saved);
            r.recall(What::Animation, saved);
            if let Some(a) = self.ask(port, &[0x21, 0x00]) {
                r.put(What::Animation, a[5] as i32);
            }
        }
        gear.settings = r.done();
    }

    fn set(&mut self, port: &dyn Port, gear: &Gear, what: What) -> bool {
        let Some(v) = gear.get(what) else { return false };
        let (a, b) = match what {
            What::Profile => (0x51, 0x00),
            What::LowBattery => (0x51, 0x37),
            What::PowerOff => (0x51, 0x38),
            What::Screen => (0x69, 0x00),
            What::ScreenBrightness => (0x68, 0x00),
            What::Animation => (0x61, 0x00),
            _ => return false,
        };
        self.send(port, &[a, b, 0, 0, v as u8])
    }

    fn light(&mut self, port: &dyn Port, _: &Gear, _: Option<usize>, light: &Light) -> bool {
        let done = self.light_packets(light).iter().all(|p| self.send(port, p));
        done && self.send(port, &[0x50, 0x55])
    }
}

#[cfg(test)]
mod tests {
    use super::{super::link::fake::Fake, *};

    fn keyboard(product: u16) -> Keyboard {
        Keyboard { model: *MODELS.iter().find(|m| m.product == product && !m.paired).unwrap() }
    }

    #[test]
    fn no_model_is_listed_twice_or_built_in() {
        for (i, a) in MODELS.iter().enumerate() {
            assert!(MODELS[..i].iter().all(|b| (a.product, a.paired) != (b.product, b.paired)), "{}", a.name);
            assert!(!crate::aura::is_built_in(a.product, a.name), "{}", a.name);
        }
    }

    #[test]
    fn reads_and_sets_the_azoth() {
        let port = Fake::default()
            .with(&[0, 0x12, 0x01], &[(6, 77), (7, 3), (9, 1)])
            .with(&[0, 0x12, 0x00], &[(11, 6), (10, 1)]);
        let mut k = keyboard(0x1A85);
        let mut gear = k.describe();
        assert!(k.poll(&port, &mut gear) && gear.ready);
        assert_eq!(gear.charge, Some(Charge { percent: 77, charging: true, parts: None }));
        let mut saved = Saved { light: Some(Light { colors: [[5; 3]; 3], ..Default::default() }), ..Default::default() };
        saved.keep(What::LowBattery, 30);
        k.read(&port, &mut gear, &saved);
        assert_eq!([What::Profile, What::PowerOff, What::LowBattery].map(|w| gear.get(w)), [0, 3, 30].map(Some));
        assert_eq!((gear.lights[0].glow, gear.lights[0].colors[0]), (Glow::Breathing, [5; 3]));
        port.changes();
        for (what, value, sent) in [
            (What::Profile, 2, [0, 0x51, 0, 0, 0, 2]),
            (What::PowerOff, 255, [0, 0x51, 0x38, 0, 0, 255]),
            (What::ScreenBrightness, 40, [0, 0x68, 0, 0, 0, 40]),
            (What::Screen, 0, [0, 0x69, 0, 0, 0, 0]),
        ] {
            assert!(gear.change(what, value) && k.set(&port, &gear, what));
            assert_eq!(port.changes(), [sent]);
        }
    }

    #[test]
    fn light_packets_match_the_model() {
        let port = Fake::default();
        let sent = |product, light: Light| {
            let mut k = keyboard(product);
            let gear = k.describe();
            assert!(k.light(&port, &gear, None, &light));
            let mut sent = port.changes();
            assert_eq!(sent.pop(), Some(vec![0, 0x50, 0x55]));
            sent
        };
        let light = Light { colors: [[1, 2, 3], [4, 5, 6], [7, 8, 9]], brightness: 80, ..Default::default() };
        assert_eq!(sent(0x1951, light), [vec![0, 0x51, 0x2C, 0, 0, 30, 80, 0, 0, 2, 1, 2, 3, 4, 5, 6]]);
        let rain = Light { glow: Glow::Rain, ..light };
        assert_eq!(sent(0x1951, rain), [vec![0, 0x51, 0x2C, 9, 0, 30, 80, 16, 0, 2, 1, 2, 3, 4, 5, 6, 7, 8, 9]]);
        let wave = Light { glow: Glow::Rainbow, speed: Speed::Fast, ..light };
        assert_eq!(sent(0x1951, wave), [vec![0, 0x51, 0x2C, 4, 0, 10, 80, 1, 0, 2]]);
        let parts = sent(0x1A83, wave);
        assert_eq!(parts, [vec![0, 0x51, 0x2C, 4, 2, 10, 80, 1, 0, 2], vec![0, 0x51, 0x2C, 4, 1], vec![0, 0x51, 0x2C, 4, 0]]);
        assert_eq!(sent(0x194B, wave)[0][5], 4);
        // The K1 has its own layout and gets the rainbow in two parts.
        assert_eq!(sent(0x1945, light), [vec![0, 0x51, 0x2C, 0, 0, 1, 80, 0, 0, 1, 2, 3]]);
        let k1 = sent(0x1945, wave);
        assert_eq!((k1[0].len(), k1[1].len()), (14, 26));
        assert_eq!(k1[0][9..], [0, 5, 255, 0, 255]);
        assert_eq!(k1[1][9..14], [0, 1, 255, 0, 0]);
    }

    #[test]
    fn every_model_takes_all_it_lists() {
        for model in MODELS {
            let mut k = Keyboard { model: *model };
            let r = model.report;
            let port = Fake::default().with(&[r, 0x12, 0x01], &[(6, 50)]).with(&[r, 0x12, 0x00], &[(11, 1)]);
            let mut gear = k.describe();
            let all = gear.settings.len();
            assert!(k.poll(&port, &mut gear), "{}", model.name);
            k.read(&port, &mut gear, &Saved::default());
            assert_eq!(gear.settings.len(), all, "{}", model.name);
            for s in gear.settings.clone() {
                assert!(k.set(&port, &gear, s.what), "{} {:?}", model.name, s.what);
            }
            for (glow, _) in gear.glows.clone() {
                assert!(k.light(&port, &gear, None, &Light { glow, ..Default::default() }));
            }
        }
    }
}
