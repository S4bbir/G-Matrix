//! Keyboard lighting. ROG laptops are lit over USB HID (vendor 0x0B05, usage page 0xFF31), others
//! through the firmware, and some new TUF models through both.
use crate::{Result, acpi::Fitted, firmware_light, hid::{self, Device}, laptop::Laptop};
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, OnceLock};

const USAGE_PAGE: u16 = 0xFF31;
const USAGE_LIGHTING: u16 = 0x0079;
const USAGE_KEYS: u16 = 0x0076;
const REPORT_LIGHTING: u8 = 0x5D;
const REPORT_KEYS: u8 = 0x5A;
/// Built-in keyboards of ASUS laptops, for models whose lighting channel has another usage.
const BUILT_IN: [u16; 24] = [
    0x1A30, 0x1854, 0x1869, 0x1866, 0x19B6, 0x1822, 0x1837, 0x184A, 0x183D, 0x8502, 0x1807, 0x17E0, 0x1ABE, 0x1B4C, 0x1B6E, 0x1B2C,
    0x8854, 0x1CE7, 0x1CE6, 0x1BF2, 0x1BF3, 0x1CD7, 0x1CD8, 0x4B42,
];

/// Whether a USB device is the keyboard of the laptop itself, which Windows only calls "N-KEY Device".
pub fn is_built_in(product: u16, name: &str) -> bool {
    BUILT_IN.contains(&product) || name.to_ascii_uppercase().contains("N-KEY")
}

/// What kind of light the keyboard has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lights {
    #[default]
    None,
    /// Brightness only.
    Level,
    /// One color, with effects.
    White,
    /// Any color for the whole keyboard, set through the firmware.
    Firmware,
    /// Any color for the whole keyboard, set over USB.
    Single,
    /// Different colors from left to right.
    Zones,
}
impl Lights {
    fn choose(laptop: &Laptop, found: firmware_light::Found, usb: bool, zones: bool) -> Self {
        let firmware = laptop.firmware_light() || !usb;
        match () {
            _ if laptop.white_light() && (usb || laptop.tuf() || found.color) => Lights::White,
            // TUF keyboards take colors even if the firmware does not list the control.
            _ if firmware && (found.color || laptop.tuf()) => Lights::Firmware,
            _ if usb && zones => Lights::Zones,
            _ if usb => Lights::Single,
            _ if found.level => Lights::Level,
            _ => Lights::None,
        }
    }
    pub fn effects(self) -> Vec<Effect> {
        use Effect::*;
        let needs_zones = |e: &Effect| matches!(e, Rainbow | Starry | Music | Gradient | Zones);
        match self {
            Lights::None | Lights::Level => vec![],
            Lights::White => vec![Static, Breathing, Strobe, Dark],
            Lights::Firmware | Lights::Single => Effect::ALL.into_iter().filter(|e| !needs_zones(e)).collect(),
            Lights::Zones => Effect::ALL.to_vec(),
        }
    }
    /// How many colors the user can pick for an effect.
    pub fn colors(self, effect: Effect) -> usize {
        match self {
            Lights::None | Lights::Level | Lights::White => 0,
            Lights::Firmware => effect.colors().min(1),
            _ => effect.colors(),
        }
    }
    /// The light as this keyboard can show it.
    fn fit(self, mut light: Lighting) -> Lighting {
        if self == Lights::White {
            light.colors = [[255; 3]; 4];
        }
        if !self.effects().contains(&light.effect) {
            light.effect = Effect::Static;
        }
        light
    }
}

/// How the keyboard of this laptop is reached. The service finds out, and the painter's thread needs it too.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Setup {
    pub lights: Lights,
    firmware: bool,
    colors: bool,
    white: bool,
    store_states: bool,
    proart: bool,
    pub others: Others,
}

/// The lights a laptop has besides its keyboard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Others {
    #[default]
    None,
    Bar,
    Logo,
    Several,
}
impl Others {
    /// From byte 13 of the keyboard's answer: 1 logo, 2 light bar, 10 and 80 lights at the back.
    fn find(laptop: &Laptop, answer: Option<&[u8]>) -> Self {
        let Some(parts) = answer.and_then(|a| a.get(13)) else {
            return if laptop.strix() { Others::Bar } else { Others::None };
        };
        match parts & 0x93 {
            // Older Strix models do not tell.
            0 if laptop.strix() => Others::Several,
            0 => Others::None,
            1 => Others::Logo,
            2 => Others::Bar,
            _ => Others::Several,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Others::None => "",
            Others::Bar => "Light bar",
            Others::Logo => "Logo",
            Others::Several => "Light bar, logo and lid",
        }
    }
}
impl Setup {
    pub fn find(laptop: &Laptop, found: firmware_light::Found, devices: &[hid::Info]) -> Self {
        let usb = is_lit(devices);
        // Until the keyboard has answered, a lamp list is the sign of several zones.
        let answer = ANSWER.get().map(Vec::as_slice);
        let zones = answer.map_or(devices.iter().any(|d| d.usage_page == 0x59), |a| matches!(a.get(9), Some(2 | 3)));
        let lights = Lights::choose(laptop, found, usb, zones);
        Self {
            lights,
            firmware: lights != Lights::None && (laptop.firmware_light() || !usb),
            colors: found.color || laptop.tuf(),
            white: laptop.white_light(),
            store_states: !laptop.keeps_no_light_states(),
            proart: laptop.proart(),
            others: if usb { Others::find(laptop, answer) } else { Others::None },
        }
    }
}
static SETUP: Mutex<Option<Setup>> = Mutex::new(None);
/// What the keyboard said about itself.
static ANSWER: OnceLock<Vec<u8>> = OnceLock::new();
pub fn use_setup(setup: Setup) {
    *SETUP.lock().unwrap_or_else(|e| e.into_inner()) = Some(setup);
}
fn setup() -> Setup {
    SETUP.lock().unwrap_or_else(|e| e.into_inner()).unwrap_or_default()
}
/// Asks the keyboard once what it has. Byte 9 of its answer is 2 for zones, 3 for single keys.
pub fn ask_for_parts() {
    if ANSWER.get().is_none() && let Ok(answer) = describe() && answer.starts_with(&[REPORT_LIGHTING, 0x05, 0x20, 0x31]) {
        let _ = ANSWER.set(answer);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Effect {
    Static,
    Breathing,
    Strobe,
    ColorCycle,
    Rainbow,
    // GMatrix works out the ones from here to `Zones` itself, so it needs to stay open.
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
    pub(crate) fn code(self) -> u8 {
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
    pub(crate) fn code(self) -> u8 {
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
    /// Also on battery while awake.
    pub battery: bool,
}
impl Default for States {
    fn default() -> Self {
        Self { boot: true, awake: true, sleep: true, shutdown: true, battery: true }
    }
}
impl States {
    fn powered(self, plugged_in: bool) -> Self {
        Self { awake: self.awake && (plugged_in || self.battery), ..self }
    }
}

/// Keyboard and logo share the first byte; light bar, lid and rear follow.
pub fn states_packet(keys: States, others: States) -> Vec<u8> {
    let bits = |s: States, table: [u8; 4]| {
        [s.boot, s.awake, s.sleep, s.shutdown].iter().zip(table).filter(|(on, _)| **on).fold(0, |b, (_, bit)| b | bit)
    };
    let first = bits(keys, [0x02, 0x08, 0x20, 0x80]) | bits(others, [0x01, 0x04, 0x10, 0x40]);
    let quarter = bits(others, [0x11, 0x22, 0x44, 0x88]);
    vec![REPORT_LIGHTING, 0xBD, 0x01, first, bits(others, [0x02, 0x05, 0x08, 0x10]), quarter, quarter, 0xFF]
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lighting {
    pub states: States,
    /// The light bar, logo and lid, when they differ from the keyboard.
    pub others: Option<States>,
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
            others: None,
            effect: Effect::Static,
            speed: Speed::Medium,
            brightness: 2,
            colors: [[255, 0, 20], [255, 60, 0], [160, 0, 255], [0, 80, 255]],
        }
    }
}

impl Lighting {
    pub fn other_states(&self) -> States {
        self.others.unwrap_or(self.states)
    }
    /// The light as it should be with this power supply.
    pub fn powered(self, plugged_in: bool) -> Self {
        Self { states: self.states.powered(plugged_in), others: self.others.map(|s| s.powered(plugged_in)), ..self }
    }
    pub fn depends_on_power(&self) -> bool {
        !self.states.battery || !self.other_states().battery
    }
}

fn effect_packet(zone: u8, code: u8, color: [u8; 3], speed: u8, second: [u8; 3]) -> Vec<u8> {
    // Breathing between two colors needs this flag.
    let two = (code == Effect::Breathing.code()) as u8;
    vec![
        REPORT_LIGHTING, 0xB3, zone, code, color[0], color[1], color[2], speed, 0, two, second[0], second[1], second[2],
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
    Device::open(channel(&hid::asus_devices(), usage).ok_or("No ASUS RGB keyboard was found.")?)
}

/// The lighting or keys channel. Most models give it a fixed usage; the rest are known by their report.
fn channel(devices: &[hid::Info], usage: u16) -> Option<&hid::Info> {
    let report = if usage == USAGE_LIGHTING { REPORT_LIGHTING } else { REPORT_KEYS };
    let usual = devices.iter().find(|d| d.usage_page == USAGE_PAGE && d.usage == usage);
    usual.or_else(|| devices.iter().find(|d| BUILT_IN.contains(&d.product) && d.feature_len > 0 && d.reports.contains(&report)))
}

pub fn is_lit(devices: &[hid::Info]) -> bool {
    channel(devices, USAGE_LIGHTING).is_some()
}

/// Sends to the lighting channel, whichever way this model listens.
fn tell(device: &Device, packet: &[u8]) -> Result<()> {
    if device.info.output_len >= packet.len() { device.write(packet) } else { device.set_feature(packet) }
}

/// The keyboard may ignore lighting until an app has introduced itself.
fn greet(device: &Device) -> Result<()> {
    let hello = |report: u8| [&[report][..], b"ASUS Tech.Inc."].concat();
    if let Ok(keys) = open(USAGE_KEYS) {
        let _ = keys.set_feature(&hello(REPORT_KEYS));
        if setup().proart {
            for start in [&[0x05, 0x20, 0x31, 0x00, 0x08][..], &[0xBA, 0xC5, 0xC4], &[0xD0, 0x8F, 0x01], &[0xD0, 0x85, 0xFF]] {
                let _ = keys.set_feature(&[&[REPORT_KEYS][..], start].concat());
            }
        }
    }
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
    let setup = setup();
    let light = &setup.lights.fit(*light);
    if !setup.firmware {
        return apply_usb(light, setup.white);
    }
    let firmware = Fitted::open().and_then(|acpi| firmware_light::apply(&acpi, light, setup.colors, setup.store_states));
    // Some models listen to only one of the two.
    let usb = open(USAGE_LIGHTING).and_then(|_| apply_usb(light, setup.white));
    if firmware.is_ok() { firmware } else { usb.or(firmware) }
}

fn apply_usb(light: &Lighting, white: bool) -> Result<()> {
    let light = &Lighting { colors: if white { [[255, 0, 0]; 4] } else { light.colors }, ..*light };
    let device = open(USAGE_LIGHTING)?;
    greet(&device)?;
    tell(&device, &states_packet(light.states, light.other_states()))?;
    if !light.effect.is_live() {
        crate::lamps::release()?;
        for packet in packets(light) {
            tell(&device, &packet)?;
        }
    }
    set_usb_brightness(light.brightness)
}

/// Shows colors on a keyboard without lamp control, without storing them.
pub(crate) fn show(colors: [[u8; 3]; 4]) -> Result<()> {
    let setup = setup();
    let whole = std::array::from_fn(|i| (colors.iter().map(|c| c[i] as u32).sum::<u32>() / 4) as u8);
    if setup.firmware && Fitted::open().and_then(|acpi| firmware_light::show(&acpi, whole)).is_ok() {
        return Ok(());
    }
    let device = open(USAGE_LIGHTING)?;
    if setup.lights != Lights::Zones {
        tell(&device, &effect_packet(0, 0, whole, 0, [0; 3]))?;
        return tell(&device, &[REPORT_LIGHTING, 0xB5, 0, 0, 0]);
    }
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
    if !setup().firmware {
        return set_usb_brightness(level);
    }
    let firmware = Fitted::open().and_then(|acpi| firmware_light::set_level(&acpi, level));
    let usb = set_usb_brightness(level);
    if firmware.is_ok() { firmware } else { usb.or(firmware) }
}

/// Fn lock on models whose keyboard, not firmware, keeps it.
pub fn set_fn_lock(on: bool) -> Result<()> {
    open(USAGE_KEYS)?.set_feature(&[REPORT_KEYS, 0xD0, 0x4E, !on as u8])
}

fn set_usb_brightness(level: u8) -> Result<()> {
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
    ScreenOff,
    FnLock,
    WindowsKey,
    /// Steps through the keyboard brightness levels.
    NextBrightness,
}
pub fn hotkey(report: &[u8]) -> Option<Hotkey> {
    if report.first() != Some(&REPORT_KEYS) {
        return None;
    }
    key_code(*report.get(1)?)
}

/// The key behind a code. USB and Windows events use the same ones.
pub fn key_code(code: u8) -> Option<Hotkey> {
    match code {
        0x7C => Some(Hotkey::MuteMicrophone),
        0xB2 | 0xB3 => Some(Hotkey::NextEffect),
        0x8A => Some(Hotkey::FnV),
        0x9E => Some(Hotkey::FnC),
        0xB5 => Some(Hotkey::FnE),
        0x6B => Some(Hotkey::Touchpad),
        0x6C => Some(Hotkey::Sleep),
        0x10 => Some(Hotkey::ScreenDimmer),
        0x20 => Some(Hotkey::ScreenBrighter),
        // The ROG key, and the same key on older, ProArt and Flow models.
        0x38 | 0x86 | 0x8B | 0x5F => Some(Hotkey::OpenApp),
        0x5D | 0x99 | 0x9D | 0xAE => Some(Hotkey::NextMode),
        0xC4 => Some(Hotkey::BrightnessUp),
        0xC5 => Some(Hotkey::BrightnessDown),
        0xC7 => Some(Hotkey::NextBrightness),
        0x33 | 0x35 => Some(Hotkey::ScreenOff),
        0x4E => Some(Hotkey::FnLock),
        0x4F => Some(Hotkey::WindowsKey),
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
        assert_eq!(states_packet(States::default(), States::default())[3..7], [0xFF, 0x1F, 0xFF, 0xFF]);
        let awake = States { boot: false, awake: true, sleep: false, shutdown: false, battery: false };
        assert_eq!(states_packet(awake, awake)[3..7], [0x0C, 0x05, 0x22, 0x22]);
        assert_eq!(states_packet(awake, awake.powered(false))[3..7], [0x08, 0, 0, 0], "the light bar can be off alone");
        assert_eq!(states_packet(awake.powered(false), awake.powered(true))[3..7], [0x04, 0x05, 0x22, 0x22]);
        assert_eq!((heat_color(20), heat_color(95)), ([0, 255, 0], [255, 0, 0]));
    }

    #[test]
    fn each_family_gets_the_light_it_has() {
        use firmware_light::Found;
        let kind = |model: &str, color, level, usb, zones| Lights::choose(&Laptop::new(model, ""), Found { color, level }, usb, zones);
        assert_eq!(kind("ROG Strix G16 G614PH", false, false, true, true), Lights::Zones);
        assert_eq!(kind("ROG Zephyrus G15 GA503QS", false, false, true, false), Lights::Single);
        assert_eq!(kind("ROG Zephyrus G14 GA401QM", false, true, true, false), Lights::White);
        assert_eq!(kind("ASUS TUF Gaming A15 FA507NV", true, true, false, false), Lights::Firmware);
        assert_eq!(kind("ASUS TUF Gaming A15 FA506IU", false, true, false, false), Lights::Firmware);
        assert_eq!(kind("ASUS TUF Gaming A16 FA617NS", false, true, false, false), Lights::White);
        assert_eq!(kind("ASUS TUF Gaming A16 FA608WI", true, true, true, false), Lights::Firmware);
        assert_eq!(kind("ASUS Zenbook 14 UX3405MA", false, true, false, false), Lights::Level);
        assert_eq!(kind("ProArt Studiobook H5600QR", false, true, false, false), Lights::Level);
        assert_eq!(kind("VivoBook ASUSLaptop X515EA", false, false, false, false), Lights::None);
        assert!(!Lights::Firmware.effects().contains(&Effect::Rainbow));
        assert_eq!(Lights::Firmware.fit(Lighting { effect: Effect::Zones, ..Default::default() }).effect, Effect::Static);
        for lights in [Lights::White, Lights::Firmware, Lights::Single, Lights::Zones] {
            assert!(lights.effects().contains(&Effect::Static) && lights.effects().contains(&Effect::Dark));
        }
    }

    #[test]
    fn other_lights_are_told_by_the_keyboard() {
        let found = |model: &str, parts: Option<u8>| {
            let answer = parts.map(|p| [&[0; 13][..], &[p]].concat());
            Others::find(&Laptop::new(model, ""), answer.as_deref())
        };
        assert_eq!(found("ROG Strix G16 G614PH", Some(2)), Others::Bar);
        assert_eq!(found("ROG Strix G16 G614PH", None), Others::Bar);
        assert_eq!(found("ROG Strix G15 G513QM", Some(0)), Others::Several);
        assert_eq!(found("ROG Zephyrus G14 GA402RJ", Some(0)), Others::None);
        assert_eq!(found("ROG Zephyrus Duo", Some(0x81)), Others::Several);
    }

    #[test]
    fn the_lighting_channel_is_found_by_usage_or_report() {
        let info = |product, usage_page, usage, reports: &[u8]| hid::Info {
            path: String::new(), name: String::new(), product, usage_page, usage, input_len: 0, output_len: 0, feature_len: 64, reports: reports.to_vec(),
        };
        assert!(is_lit(&[info(0x19B6, 0xFF31, 0x79, &[])]));
        assert!(is_lit(&[info(0x1866, 0xFF31, 0x80, &[0x5D])]));
        assert!(!is_lit(&[info(0x1866, 0xFF31, 0x76, &[0x5A]), info(0x1A92, 0xFF01, 1, &[0x5D])]), "a mouse is not a keyboard");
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
