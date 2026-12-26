//! Keyboard lighting over USB HID (vendor 0x0B05, usage page 0xFF31).
use crate::{Result, hid::{self, Device}};
use serde::{Deserialize, Serialize};

const USAGE_PAGE: u16 = 0xFF31;
const USAGE_LIGHTING: u16 = 0x0079;
const USAGE_KEYS: u16 = 0x0076;
const REPORT_LIGHTING: u8 = 0x5D;
const REPORT_KEYS: u8 = 0x5A;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Effect {
    Static,
    Breathing,
    Strobe,
    ColorCycle,
    Rainbow,
    // G-Matrix works out the ones from here to `Zones` itself, so it needs to stay open.
    Starry,
    Music,
    Heatmap,
    Ambient,
    MusicPulse,
    BatteryLevel,
    GpuColor,
    Gradient,
    Zones,
    Dark,
}

impl Effect {
    pub const ALL: [Effect; 15] = [
        Effect::Static,
        Effect::Breathing,
        Effect::Strobe,
        Effect::ColorCycle,
        Effect::Rainbow,
        Effect::Starry,
        Effect::Music,
        Effect::MusicPulse,
        Effect::Heatmap,
        Effect::Ambient,
        Effect::BatteryLevel,
        Effect::GpuColor,
        Effect::Gradient,
        Effect::Zones,
        Effect::Dark,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Effect::Static => "Static",
            Effect::Breathing => "Breathing",
            Effect::Strobe => "Strobing",
            Effect::ColorCycle => "Color Cycle",
            Effect::Rainbow => "Rainbow",
            Effect::Starry => "Starry Night",
            Effect::Music => "Music",
            Effect::MusicPulse => "Music Pulse",
            Effect::Heatmap => "Smart",
            Effect::Ambient => "Adaptive Color",
            Effect::BatteryLevel => "Battery",
            Effect::GpuColor => "GPU Mode",
            Effect::Gradient => "Gradient",
            Effect::Zones => "Four Zones",
            Effect::Dark => "Dark (Off)",
        }
    }
    pub fn about(self) -> &'static str {
        match self {
            Effect::Starry => "Zones light up and fade at random.",
            Effect::Music => "Bass to treble, from left to right, for any sound the laptop plays.",
            Effect::MusicPulse => "The whole keyboard flashes with the beat.",
            Effect::Heatmap => "Green when the processor is cool, red when it is hot.",
            Effect::Ambient => "Takes its colors from the screen.",
            Effect::BatteryLevel => "Green when the battery is full, red when it is empty.",
            Effect::GpuColor => "Red for Ultimate, yellow for Standard, green for Eco.",
            _ => "",
        }
    }
    fn code(self) -> u8 {
        match self {
            Effect::Breathing => 1,
            Effect::ColorCycle => 2,
            Effect::Rainbow => 3,
            Effect::Strobe => 10,
            _ => 0,
        }
    }
    /// How many colours the user can pick for this effect.
    pub fn colors(self) -> usize {
        match self {
            Effect::Static | Effect::Strobe | Effect::Music | Effect::MusicPulse => 1,
            Effect::Breathing | Effect::Starry | Effect::Gradient => 2,
            Effect::Zones => 4,
            _ => 0,
        }
    }
    /// The keyboard cannot do it alone.
    pub fn is_live(self) -> bool {
        !matches!(self, Effect::Static | Effect::Dark) && self.code() == 0
    }
    pub fn has_speed(self) -> bool {
        self.code() != 0 || self == Effect::Starry
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Speed {
    Slow,
    Medium,
    Fast,
}
impl Speed {
    pub const ALL: [Speed; 3] = [Speed::Slow, Speed::Medium, Speed::Fast];
    pub fn name(self) -> &'static str {
        match self {
            Speed::Slow => "Slow",
            Speed::Medium => "Medium",
            Speed::Fast => "Fast",
        }
    }
    fn code(self) -> u8 {
        match self {
            Speed::Slow => 0xE1,
            Speed::Medium => 0xEB,
            Speed::Fast => 0xF5,
        }
    }
}

/// When the lights may be on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct States {
    pub boot: bool,
    pub awake: bool,
    pub sleep: bool,
    pub shutdown: bool,
}
impl Default for States {
    fn default() -> Self {
        Self { boot: true, awake: true, sleep: true, shutdown: true }
    }
}

/// Keyboard and logo share the first byte; light bar, lid and rear follow.
pub fn states_packet(s: States) -> Vec<u8> {
    let bits = |table: [u8; 4]| {
        [s.boot, s.awake, s.sleep, s.shutdown].iter().zip(table).filter(|(on, _)| **on).fold(0, |b, (_, bit)| b | bit)
    };
    let quarter = bits([0x11, 0x22, 0x44, 0x88]);
    vec![REPORT_LIGHTING, 0xBD, 0x01, bits([0x03, 0x0C, 0x30, 0xC0]), bits([0x02, 0x05, 0x08, 0x10]), quarter, quarter, 0xFF]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lighting {
    pub states: States,
    pub effect: Effect,
    pub speed: Speed,
    /// 0 (off) to 3.
    pub brightness: u8,
    pub colors: [[u8; 3]; 4],
}
impl Default for Lighting {
    fn default() -> Self {
        Self {
            states: States::default(),
            effect: Effect::Static,
            speed: Speed::Medium,
            brightness: 2,
            colors: [[255, 0, 20], [255, 60, 0], [160, 0, 255], [0, 80, 255]],
        }
    }
}

fn effect_packet(zone: u8, code: u8, color: [u8; 3], speed: u8, second: [u8; 3]) -> Vec<u8> {
    vec![
        REPORT_LIGHTING, 0xB3, zone, code, color[0], color[1], color[2], speed, 0, 0, second[0], second[1], second[2],
    ]
}

/// The feature reports that produce `light`, in order.
pub fn packets(light: &Lighting) -> Vec<Vec<u8>> {
    let code = light.effect.code();
    let mut out = match light.effect {
        Effect::Zones => (0..4).map(|z| effect_packet(z as u8 + 1, code, light.colors[z], 0, [0; 3])).collect(),
        Effect::Dark => vec![effect_packet(0, 0, [0; 3], 0, [0; 3])],
        effect => {
            let speed = if effect.code() != 0 { light.speed.code() } else { 0 };
            let second = if effect == Effect::Breathing { light.colors[1] } else { [0; 3] };
            vec![effect_packet(0, code, light.colors[0], speed, second)]
        }
    };
    out.push(vec![REPORT_LIGHTING, 0xB5, 0, 0, 0]);
    out.push(vec![REPORT_LIGHTING, 0xB4]);
    out
}

pub fn brightness_packet(report: u8, level: u8) -> Vec<u8> {
    vec![report, 0xBA, 0xC5, 0xC4, level.min(3)]
}

fn open(usage: u16) -> Result<Device> {
    let info = hid::asus_devices()
        .into_iter()
        .find(|d| d.usage_page == USAGE_PAGE && d.usage == usage)
        .ok_or("No ASUS RGB keyboard was found.")?;
    Device::open(&info)
}

pub fn is_lit(devices: &[hid::Info]) -> bool {
    devices.iter().any(|d| d.usage_page == USAGE_PAGE && d.usage == USAGE_LIGHTING)
}
pub fn available() -> bool {
    is_lit(&hid::asus_devices())
}

/// Sends to the lighting channel, whichever way this model listens.
fn tell(device: &Device, packet: &[u8]) -> Result<()> {
    if device.info.output_len >= packet.len() { device.write(packet) } else { device.set_feature(packet) }
}

/// The keyboard may ignore lighting until an app has introduced itself.
fn greet(device: &Device) -> Result<()> {
    let hello = |report: u8| [&[report][..], b"ASUS Tech.Inc."].concat();
    let _ = open(USAGE_KEYS).and_then(|d| d.set_feature(&hello(REPORT_KEYS)));
    tell(device, &[REPORT_LIGHTING, 0xB9])?;
    tell(device, &hello(REPORT_LIGHTING))
}

/// What the keyboard says about itself. An answer proves that it hears the lighting channel.
pub fn describe() -> Result<Vec<u8>> {
    let device = open(USAGE_LIGHTING)?;
    greet(&device)?;
    tell(&device, &[REPORT_LIGHTING, 0x05, 0x20, 0x31, 0x00, 0x20])?;
    device.get_feature(REPORT_LIGHTING)
}

pub(crate) fn lamps_on() -> Result<()> {
    open(USAGE_LIGHTING)?.set_feature(&[REPORT_LIGHTING, 0xC0, 0x03, 0x01])
}
pub(crate) fn lamps_off() -> Result<()> {
    open(USAGE_LIGHTING)?.set_feature(&[REPORT_LIGHTING, 0xC0, 0x04, 0x01, 0x01])
}

/// Sets the light states and brightness, and starts an effect the keyboard runs itself.
/// For the others, `lamps::Canvas` draws the colors.
pub fn apply(light: &Lighting) -> Result<()> {
    let device = open(USAGE_LIGHTING)?;
    greet(&device)?;
    tell(&device, &states_packet(light.states))?;
    if !light.effect.is_live() {
        crate::lamps::release()?;
        for packet in packets(light) {
            tell(&device, &packet)?;
        }
    }
    set_brightness(light.brightness)
}

/// Shows four colors on a keyboard without lamp control, without storing them.
pub(crate) fn show_zones(colors: [[u8; 3]; 4]) -> Result<()> {
    let device = open(USAGE_LIGHTING)?;
    let mut packets = packets(&Lighting { effect: Effect::Zones, colors, ..Default::default() });
    packets.pop(); // The last packet is the one that stores.
    packets.iter().try_for_each(|p| tell(&device, p))
}

/// Green to red as the processor warms from 45 to 95 degrees.
pub fn heat_color(temp: u16) -> [u8; 3] {
    let t = ((temp as f32 - 45.0) / 50.0).clamp(0.0, 1.0);
    if t < 0.5 { [(t * 510.0) as u8, 255, 0] } else { [255, ((1.0 - t) * 510.0) as u8, 0] }
}
pub fn battery_color(percent: u8) -> [u8; 3] {
    let t = percent.min(100) as f32 / 100.0;
    [((1.0 - t) * 255.0) as u8, (t * 255.0) as u8, 0]
}

pub fn set_brightness(level: u8) -> Result<()> {
    // Models differ in which channel they listen to, so one success is enough.
    let lighting = open(USAGE_LIGHTING).and_then(|d| d.set_feature(&brightness_packet(REPORT_LIGHTING, level)));
    let keys = open(USAGE_KEYS).and_then(|d| d.set_feature(&brightness_packet(REPORT_KEYS, level)));
    lighting.or(keys)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Hotkey {
    OpenApp,
    NextMode,
    BrightnessUp,
    BrightnessDown,
    NextEffect,
    MuteMicrophone,
    /// Keys without a fixed job.
    FnV,
    FnC,
    FnE,
    Touchpad,
    Sleep,
    ScreenDimmer,
    ScreenBrighter,
}
pub fn hotkey(report: &[u8]) -> Option<Hotkey> {
    if report.first() != Some(&REPORT_KEYS) {
        return None;
    }
    match report.get(1)? {
        0x7C => Some(Hotkey::MuteMicrophone),
        0xB3 => Some(Hotkey::NextEffect),
        0x8A => Some(Hotkey::FnV),
        0x9E => Some(Hotkey::FnC),
        0xB5 => Some(Hotkey::FnE),
        0x6B => Some(Hotkey::Touchpad),
        0x6C => Some(Hotkey::Sleep),
        0x10 => Some(Hotkey::ScreenDimmer),
        0x20 => Some(Hotkey::ScreenBrighter),
        0x38 => Some(Hotkey::OpenApp),
        0xAE => Some(Hotkey::NextMode),
        0xC4 => Some(Hotkey::BrightnessUp),
        0xC5 => Some(Hotkey::BrightnessDown),
        _ => None,
    }
}

/// Reads special keys until `keep_going` says stop.
pub fn listen(mut on_key: impl FnMut(Hotkey), keep_going: impl Fn() -> bool) -> Result<()> {
    let device = open(USAGE_KEYS)?;
    while keep_going() {
        if let Some(key) = hotkey(&device.read(500)?) {
            on_key(key);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn static_effect_packets() {
        let light = Lighting { colors: [[1, 2, 3]; 4], ..Default::default() };
        let p = packets(&light);
        assert_eq!(p[0], [0x5D, 0xB3, 0, 0, 1, 2, 3, 0, 0, 0, 0, 0, 0]);
        assert_eq!(p[1][1], 0xB5);
        assert_eq!(p[2][1], 0xB4);
        let off = packets(&Lighting { effect: Effect::Dark, ..light });
        assert_eq!(off[0][3..7], [0; 4]);
    }

    #[test]
    fn the_keyboard_runs_only_its_own_effects() {
        let own = [Effect::Static, Effect::Breathing, Effect::Strobe, Effect::ColorCycle, Effect::Rainbow, Effect::Dark];
        for e in Effect::ALL {
            assert_eq!(e.is_live(), !own.contains(&e), "{e:?}");
        }
    }

    #[test]
    fn light_states_match_the_firmware_bits() {
        assert_eq!(states_packet(States::default())[3..7], [0xFF, 0x1F, 0xFF, 0xFF]);
        let awake = States { boot: false, awake: true, sleep: false, shutdown: false };
        assert_eq!(states_packet(awake)[3..7], [0x0C, 0x05, 0x22, 0x22]);
        assert_eq!((heat_color(20), heat_color(95)), ([0, 255, 0], [255, 0, 0]));
    }

    #[test]
    fn zones_get_their_own_color() {
        let light = Lighting { effect: Effect::Zones, ..Default::default() };
        let p = packets(&light);
        assert_eq!(p.len(), 6);
        for z in 0..4 {
            assert_eq!(p[z][2], z as u8 + 1);
            assert_eq!(p[z][4..7], light.colors[z]);
        }
    }

    #[test]
    fn brightness_is_limited_and_keys_decode() {
        assert_eq!(brightness_packet(0x5D, 9)[4], 3);
        assert_eq!(hotkey(&[0x5A, 0xAE, 0]), Some(Hotkey::NextMode));
        assert_eq!(hotkey(&[0x5D, 0xAE, 0]), None);
        assert_eq!(hotkey(&[]), None);
    }
}
