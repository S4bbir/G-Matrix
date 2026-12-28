//! ASUS mice, mouse mats and docks.
use super::{Charge, Driver, Form, Gear, Glow, Kind, Light, Reading, Saved, Uses, What, link::Port, pack, power_off, setting, unpack};
use crate::aura::Speed;

/// Where a value is in the answer to `12 04 00`, and the number it is set with.
#[derive(Clone, Copy)]
struct Place(usize, u8);

#[derive(Clone, Copy, PartialEq)]
enum LiftOff {
    None,
    New,
    Old,
}

/// How the light is read.
#[derive(Clone, Copy, PartialEq)]
enum Reads {
    /// One question for each zone.
    Each,
    /// One answer with five bytes for each zone.
    Five,
    Pink,
    Mat,
    Never,
}
/// How the light is set.
#[derive(Clone, Copy, PartialEq)]
enum Paints {
    Usual,
    /// Other speeds for the rainbow.
    Old,
    /// Without zones.
    Plain,
    Pink,
    Mat,
    Dock,
}

#[derive(Clone, Copy)]
struct Lamp {
    /// 0 logo, 1 scroll wheel, 2 underglow.
    zones: &'static [u8],
    glows: &'static [Glow],
    max: u8,
    reads: Reads,
    paints: Paints,
    /// "Reactive" has number 3 instead of 4.
    react_is_3: bool,
    off_is_ff: bool,
    free_zones: bool,
}

/// The hexadecimal number a mouse has on USB, or behind the shared receiver.
#[derive(Clone, Copy)]
pub(super) struct Model {
    pub product: u16,
    pub path: &'static str,
    pub report: u8,
    pub paired: bool,
    pub name: &'static str,
    kind: Kind,
    profiles: u8,
    stages: u8,
    /// Which stage is in use can be changed.
    pick_stage: bool,
    stages_from_0: bool,
    more_stages: bool,
    dpi: (i32, i32),
    step: i32,
    two_axes: bool,
    stage_colors: bool,
    /// The slowest and fastest polling rate, as steps from 125 Hz.
    rates: (u8, u8),
    rate: Place,
    snap: Option<Place>,
    debounce: Option<Place>,
    tuning: Option<(i32, i32)>,
    lift_off: LiftOff,
    acceleration: bool,
    motion_sync: bool,
    zone_mode: bool,
    battery: bool,
    /// The battery is told in quarters.
    quarters: bool,
    /// Where charge, time to turn off, profile and stage are.
    bytes: [usize; 4],
    power_off: bool,
    /// Step, highest value and what one step is on the device.
    low_battery: Option<(i32, i32, i32)>,
    lamp: Option<Lamp>,
}

const SNAP: Option<Place> = Some(Place(17, 6));
const OLD_SNAP: Option<Place> = Some(Place(13, 4));
const DEBOUNCE: Option<Place> = Some(Place(15, 5));
const OLD_DEBOUNCE: Option<Place> = Some(Place(11, 3));
const OLD_RATE: Place = Place(9, 2);
const LOW: Option<(i32, i32, i32)> = Some((10, 50, 1));
const FAST: (u8, u8) = (0, 3);
const DEGREES: Option<(i32, i32)> = Some((20, 1));
const FIVE_DEGREES: Option<(i32, i32)> = Some((20, 5));

use Glow::*;
const EVERY: &[Glow] = &[Static, Breathing, ColorCycle, Rainbow, React, Comet, Battery, Off];
const SIX: &[Glow] = &[Static, Breathing, ColorCycle, Rainbow, React, Comet];
const FOUR: &[Glow] = &[Static, Breathing, ColorCycle, React];
const WITH_BATTERY: &[Glow] = &[Static, Breathing, ColorCycle, React, Battery];
const WITH_OFF: &[Glow] = &[Static, Breathing, ColorCycle, React, Battery, Off];
const NO_BATTERY: &[Glow] = &[Static, Breathing, ColorCycle, React, Off];
const LOGO: &[u8] = &[0];
const WHEEL: &[u8] = &[1];
const TWO: &[u8] = &[0, 1];
const THREE: &[u8] = &[0, 1, 2];

const LAMP: Lamp =
    Lamp { zones: LOGO, glows: EVERY, max: 100, reads: Reads::Each, paints: Paints::Usual, react_is_3: false, off_is_ff: false, free_zones: false };
/// Older mice have four brightness levels and tell all zones at once.
const OLD_LAMP: Lamp = Lamp { max: 4, reads: Reads::Five, ..LAMP };
const fn lamp(zones: &'static [u8], glows: &'static [Glow]) -> Option<Lamp> {
    Some(Lamp { zones, glows, ..LAMP })
}

const BASE: Model = Model {
    product: 0,
    path: "mi_00",
    report: 0,
    paired: false,
    name: "",
    kind: Kind::Mouse,
    profiles: 5,
    stages: 4,
    pick_stage: true,
    stages_from_0: false,
    more_stages: false,
    dpi: (100, 36_000),
    step: 50,
    two_axes: false,
    stage_colors: false,
    rates: FAST,
    rate: Place(13, 4),
    snap: None,
    debounce: None,
    tuning: None,
    lift_off: LiftOff::None,
    acceleration: false,
    motion_sync: false,
    zone_mode: false,
    battery: true,
    quarters: false,
    bytes: [5, 6, 11, 12],
    power_off: false,
    low_battery: None,
    lamp: None,
};
/// The common features of newer mice.
const NEW: Model =
    Model { two_axes: true, stage_colors: true, snap: SNAP, tuning: DEGREES, lift_off: LiftOff::New, power_off: true, low_battery: LOW, ..BASE };

const CHAKRAM: Model = Model {
    product: 0x18E5,
    name: "ROG Chakram (Wireless)",
    profiles: 3,
    pick_stage: false,
    dpi: (100, 16_000),
    step: 100,
    snap: SNAP,
    debounce: DEBOUNCE,
    lift_off: LiftOff::New,
    quarters: true,
    power_off: true,
    low_battery: Some((25, 100, 25)),
    lamp: Some(Lamp { zones: THREE, ..OLD_LAMP }),
    ..BASE
};
const CHAKRAM_X: Model = Model {
    product: 0x1A1A,
    name: "ROG Chakram X (Wireless)",
    rates: (1, 3),
    debounce: DEBOUNCE,
    lamp: lamp(THREE, EVERY),
    ..NEW
};
const GLADIUS_2: Model = Model {
    product: 0x1877,
    path: "mi_02",
    name: "ROG Gladius II Origin",
    profiles: 1,
    stages: 2,
    dpi: (100, 12_000),
    step: 100,
    rate: OLD_RATE,
    snap: OLD_SNAP,
    debounce: OLD_DEBOUNCE,
    lift_off: LiftOff::New,
    battery: false,
    lamp: Some(Lamp { zones: THREE, glows: SIX, paints: Paints::Old, ..OLD_LAMP }),
    ..BASE
};
const GLADIUS_3_AIMPOINT: Model =
    Model { product: 0x1A72, name: "ROG Gladius III Aimpoint (Wireless)", debounce: DEBOUNCE, lamp: lamp(THREE, EVERY), ..NEW };
const GLADIUS_3: Model = Model {
    product: 0x197F,
    name: "ROG Gladius III (Wireless)",
    dpi: (100, 26_000),
    snap: SNAP,
    debounce: DEBOUNCE,
    lift_off: LiftOff::New,
    power_off: true,
    low_battery: LOW,
    lamp: lamp(THREE, EVERY),
    ..BASE
};
const HARPE: Model = Model {
    product: 0x1A94,
    name: "ROG Harpe Ace Aim Lab Edition (Wireless)",
    dpi: (50, 36_000),
    debounce: DEBOUNCE,
    tuning: Some((30, 1)),
    acceleration: true,
    lamp: lamp(WHEEL, WITH_OFF),
    ..NEW
};
const HARPE_MINI: Model = Model {
    product: 0x1B63,
    name: "ROG Harpe Ace Mini (Wired)",
    more_stages: true,
    dpi: (100, 42_000),
    tuning: FIVE_DEGREES,
    lamp: lamp(WHEEL, WITH_OFF),
    ..NEW
};
const HARPE_2: Model = Model {
    product: 0x1C69,
    name: "ROG Harpe II Ace (Wired)",
    more_stages: true,
    dpi: (100, 42_000),
    rates: (0, 6),
    motion_sync: true,
    lamp: lamp(WHEEL, WITH_OFF),
    ..NEW
};
const HARPE_2_AIR: Model =
    Model { product: 0x1AD0, path: AIR, report: 3, name: "ROG Harpe II Ace (Wireless)", zone_mode: true, ..HARPE_2 };
const KERIS_2_ACE: Model =
    Model { product: 0x1B16, name: "ROG Keris II Ace (Wired)", dpi: (100, 42_000), tuning: FIVE_DEGREES, lamp: lamp(LOGO, WITH_OFF), ..NEW };
const KERIS_2: Model = Model {
    product: 0x1C0C,
    name: "ROG Keris II Origin (Wired)",
    more_stages: true,
    dpi: (100, 42_000),
    tuning: FIVE_DEGREES,
    lamp: Some(Lamp { zones: THREE, glows: WITH_OFF, free_zones: true, ..LAMP }),
    ..NEW
};
const KERIS: Model = Model {
    product: 0x1960,
    name: "ROG Keris (Wireless)",
    profiles: 3,
    pick_stage: false,
    dpi: (100, 16_000),
    step: 100,
    snap: SNAP,
    debounce: DEBOUNCE,
    lift_off: LiftOff::Old,
    quarters: true,
    power_off: true,
    low_battery: Some((25, 50, 25)),
    lamp: Some(Lamp { zones: TWO, glows: WITH_OFF, max: 4, off_is_ff: true, ..LAMP }),
    ..BASE
};
const KERIS_AIMPOINT: Model =
    Model { product: 0x1A68, name: "ROG Keris Wireless Aimpoint (Wireless)", debounce: DEBOUNCE, lamp: lamp(LOGO, WITH_BATTERY), ..NEW };
const MD301: Model = Model {
    product: 0x1CD3,
    path: "mi_03",
    name: "ProArt Mouse MD301 (Wireless)",
    profiles: 3,
    stages: 3,
    dpi: (100, 8000),
    debounce: DEBOUNCE,
    power_off: true,
    ..BASE
};
const PUGIO_2: Model = Model { product: 0x1908, name: "ROG Pugio II (Wireless)", ..CHAKRAM };
const SPATHA_X: Model = Model {
    product: 0x1979,
    name: "ROG Spatha X (Wireless)",
    dpi: (100, 19_000),
    stage_colors: true,
    rates: (1, 3),
    snap: SNAP,
    lift_off: LiftOff::New,
    power_off: true,
    low_battery: LOW,
    lamp: lamp(THREE, EVERY),
    ..BASE
};
const IMPACT_2: Model = Model {
    product: 0x18E1,
    name: "ROG Strix Impact II",
    profiles: 3,
    dpi: (100, 6200),
    step: 100,
    snap: SNAP,
    debounce: DEBOUNCE,
    battery: false,
    lamp: Some(Lamp { zones: THREE, glows: FOUR, react_is_3: true, ..OLD_LAMP }),
    ..BASE
};
const IMPACT_2_AIR: Model = Model {
    product: 0x1949,
    name: "ROG Strix Impact II (Wireless)",
    lamp: Some(Lamp { zones: TWO, glows: WITH_OFF, off_is_ff: true, ..OLD_LAMP }),
    ..KERIS
};
const TUF_M3: Model = Model {
    product: 0x1910,
    path: "mi_01",
    name: "TUF Gaming M3",
    profiles: 1,
    dpi: (100, 7000),
    step: 100,
    snap: SNAP,
    debounce: DEBOUNCE,
    battery: false,
    lamp: Some(Lamp { glows: FOUR, max: 4, react_is_3: true, ..LAMP }),
    ..BASE
};
const TUF_M4: Model = Model {
    product: 0x19F4,
    name: "TUF Gaming M4 (Wireless)",
    profiles: 3,
    dpi: (100, 12_000),
    step: 100,
    snap: SNAP,
    debounce: DEBOUNCE,
    power_off: true,
    low_battery: LOW,
    ..BASE
};
const TX_MINI: Model = Model { product: 0x1AF5, name: "TX Gaming Mouse Mini (Wireless)", step: 50, two_axes: true, ..TUF_M4 };
const MIKU: Model = Model { product: 0x1C57, name: "TUF Gaming Mini Miku Edition (Wireless)", lamp: Some(LAMP), ..TX_MINI };
const BALTEUS: Model = Model {
    product: 0x1890,
    path: "col02",
    report: 0xEE,
    name: "ROG Balteus Qi",
    kind: Kind::Mat,
    profiles: 0,
    stages: 0,
    battery: false,
    lamp: Some(Lamp { glows: &[Static, Breathing, ColorCycle, Rainbow, Comet], max: 4, reads: Reads::Mat, paints: Paints::Mat, ..LAMP }),
    ..BASE
};

/// Where mice are behind the shared receiver.
const AIR: &str = "mi_02&col03";
const fn paired(product: u16, name: &'static str, model: Model) -> Model {
    Model { product, name, path: AIR, report: 3, paired: true, ..model }
}
const fn also(product: u16, name: &'static str, model: Model) -> Model {
    Model { product, name, ..model }
}
const fn cable(product: u16, name: &'static str, model: Model) -> Model {
    Model { product, name, battery: false, power_off: false, low_battery: None, ..model }
}

pub(super) static MODELS: &[Model] = &[
    CHAKRAM,
    also(0x18E3, "ROG Chakram (Wired)", CHAKRAM),
    Model {
        debounce: None,
        lift_off: LiftOff::Old,
        lamp: Some(Lamp { zones: TWO, glows: FOUR, react_is_3: true, ..OLD_LAMP }),
        ..cable(0x1958, "ROG Chakram Core", CHAKRAM)
    },
    CHAKRAM_X,
    Model { rates: (1, 6), ..also(0x1A18, "ROG Chakram X (Wired)", CHAKRAM_X) },
    GLADIUS_2,
    Model { profiles: 3, ..also(0x1845, "ROG Gladius II", GLADIUS_2) },
    Model {
        profiles: 3,
        lamp: Some(Lamp { zones: &[1, 2], glows: SIX, reads: Reads::Pink, paints: Paints::Pink, ..OLD_LAMP }),
        ..also(0x18CD, "ROG Gladius II PNK LTD", GLADIUS_2)
    },
    also(0x18B1, "ROG Gladius II Origin COD", GLADIUS_2),
    Model { lamp: Some(Lamp { zones: TWO, glows: FOUR, react_is_3: true, ..OLD_LAMP }), ..also(0x18DD, "ROG Gladius II Core", IMPACT_2) },
    Model {
        dpi: (100, 16_000),
        tuning: DEGREES,
        lift_off: LiftOff::None,
        battery: true,
        quarters: true,
        power_off: true,
        low_battery: Some((25, 50, 1)),
        lamp: Some(Lamp { zones: TWO, glows: WITH_BATTERY, paints: Paints::Old, ..OLD_LAMP }),
        ..also(0x18A0, "ROG Gladius II Wireless", GLADIUS_2)
    },
    GLADIUS_3_AIMPOINT,
    also(0x1A70, "ROG Gladius III Aimpoint (Wired)", GLADIUS_3_AIMPOINT),
    Model { lamp: lamp(LOGO, EVA_2), ..also(0x1B0C, "ROG Gladius III Eva 2 (Wireless)", GLADIUS_3_AIMPOINT) },
    Model { lamp: lamp(LOGO, EVA_2), ..also(0x1B0A, "ROG Gladius III Eva 2 (Wired)", GLADIUS_3_AIMPOINT) },
    paired(0x1A72, "ROG Gladius III Aimpoint", GLADIUS_3_AIMPOINT),
    GLADIUS_3,
    also(0x197D, "ROG Gladius III (Wired)", GLADIUS_3),
    Model { lamp: lamp(THREE, SIX), ..cable(0x197B, "ROG Gladius III", GLADIUS_3) },
    HARPE,
    also(0x1A92, "ROG Harpe Ace Aim Lab Edition (Wired)", HARPE),
    paired(0x1A94, "ROG Harpe Ace Aim Lab Edition", HARPE),
    Model { dpi: (50, 42_000), ..also(0x1B67, "ROG Harpe Ace Extreme (Wired)", HARPE) },
    Model { dpi: (50, 42_000), ..paired(0x1B68, "ROG Harpe Ace Extreme", HARPE) },
    Model { dpi: (50, 42_000), ..paired(0x1B69, "ROG Harpe Ace Extreme", HARPE) },
    HARPE_MINI,
    paired(0x1B65, "ROG Harpe Ace Mini", HARPE_MINI),
    Model { dpi: (100, 12_000), two_axes: false, lamp: lamp(WHEEL, NO_BATTERY), ..cable(0x1C8F, "ROG Harpe Mini Core", HARPE_MINI) },
    HARPE_2,
    HARPE_2_AIR,
    KERIS_2_ACE,
    paired(0x1B18, "ROG Keris II Ace", KERIS_2_ACE),
    paired(0x1B1A, "ROG Keris II Ace", KERIS_2_ACE),
    KERIS_2,
    paired(0x1C0E, "ROG Keris II Origin", KERIS_2),
    also(0x1D4C, "ROG Keris II Origin KJP (Wired)", KERIS_2),
    paired(0x1D4E, "ROG Keris II Origin KJP", KERIS_2),
    KERIS,
    cable(0x195C, "ROG Keris", KERIS),
    also(0x195E, "ROG Keris (Wired)", KERIS),
    also(0x1A59, "ROG Keris EVA Edition", KERIS),
    also(0x1A57, "ROG Keris EVA Edition (Wired)", KERIS),
    KERIS_AIMPOINT,
    also(0x1A66, "ROG Keris Wireless Aimpoint (Wired)", KERIS_AIMPOINT),
    paired(0x1A68, "ROG Keris Wireless Aimpoint", KERIS_AIMPOINT),
    paired(0x1A6A, "ROG Keris Wireless Aimpoint", KERIS_AIMPOINT),
    Model {
        product: 0x1A24,
        path: "mi_02",
        name: "ASUS Mouse MD200",
        profiles: 4,
        stages: 2,
        dpi: (100, 4200),
        rates: (0, 1),
        debounce: DEBOUNCE,
        ..BASE
    },
    MD301,
    also(0x1CD5, "ProArt Mouse MD301 (Wired)", MD301),
    Model {
        product: 0x1846,
        path: "mi_02",
        name: "ROG Pugio",
        profiles: 3,
        stages: 2,
        dpi: (50, 7200),
        rate: Place(9, 4),
        snap: SNAP,
        lift_off: LiftOff::New,
        battery: false,
        lamp: Some(Lamp { zones: THREE, glows: SIX, paints: Paints::Old, ..OLD_LAMP }),
        ..BASE
    },
    PUGIO_2,
    also(0x1906, "ROG Pugio II (Wired)", PUGIO_2),
    SPATHA_X,
    also(0x1977, "ROG Spatha X (Wired)", SPATHA_X),
    Model {
        product: 0x18B4,
        path: "mi_01",
        name: "ROG Strix Carry (Wireless)",
        profiles: 3,
        stages: 2,
        pick_stage: false,
        dpi: (50, 7200),
        rate: OLD_RATE,
        snap: OLD_SNAP,
        debounce: OLD_DEBOUNCE,
        lift_off: LiftOff::New,
        quarters: true,
        bytes: [7, 5, 10, 11],
        power_off: true,
        ..BASE
    },
    Model {
        product: 0x185B,
        name: "ROG Strix Evolve",
        profiles: 2,
        stages: 2,
        dpi: (50, 7200),
        step: 100,
        snap: SNAP,
        debounce: DEBOUNCE,
        lift_off: LiftOff::New,
        battery: false,
        lamp: Some(Lamp { glows: FOUR, max: 4, ..LAMP }),
        ..BASE
    },
    Model {
        product: 0x1847,
        path: "mi_02",
        name: "ROG Strix Impact",
        profiles: 1,
        stages: 2,
        dpi: (100, 5000),
        rate: OLD_RATE,
        debounce: OLD_DEBOUNCE,
        battery: false,
        lamp: Some(Lamp { glows: FOUR, paints: Paints::Plain, ..OLD_LAMP }),
        ..BASE
    },
    IMPACT_2,
    also(0x1956, "ROG Strix Impact II Electro Punk", IMPACT_2),
    also(0x19D2, "ROG Strix Impact II Moonlight White", IMPACT_2),
    IMPACT_2_AIR,
    also(0x1947, "ROG Strix Impact II (Wired)", IMPACT_2_AIR),
    Model {
        product: 0x1A88,
        name: "ROG Strix Impact III",
        profiles: 3,
        dpi: (100, 12_000),
        snap: SNAP,
        battery: false,
        lamp: lamp(TWO, NO_BATTERY),
        ..BASE
    },
    Model { tuning: FIVE_DEGREES, lamp: lamp(WHEEL, WITH_OFF), ..paired(0x1AD7, "ROG Strix Impact III Wireless", NEW) },
    TUF_M3,
    Model {
        path: "mi_02",
        dpi: (100, 8000),
        step: 50,
        stage_colors: true,
        stages_from_0: true,
        lamp: Some(Lamp { glows: FOUR, react_is_3: true, ..LAMP }),
        ..also(0x1A9B, "TUF Gaming M3 (Gen II)", TUF_M3)
    },
    Model {
        product: 0x1A03,
        name: "TUF Gaming M4 Air",
        profiles: 3,
        dpi: (100, 16_000),
        step: 100,
        snap: SNAP,
        lift_off: LiftOff::New,
        battery: false,
        ..BASE
    },
    TUF_M4,
    also(0x1A8D, "TX Gaming Mouse (Wireless)", TUF_M4),
    TX_MINI,
    also(0x1AF3, "TX Gaming Mouse Mini (Wired)", TX_MINI),
    MIKU,
    also(0x1C56, "TUF Gaming Mini Miku Edition (Wired)", MIKU),
    Model {
        path: "mi_02",
        profiles: 3,
        stages: 2,
        dpi: (100, 6200),
        rate: OLD_RATE,
        snap: OLD_SNAP,
        debounce: OLD_DEBOUNCE,
        ..also(0x1898, "TUF Gaming M5", TUF_M3)
    },
    BALTEUS,
    also(0x1891, "ROG Balteus", BALTEUS),
    Model {
        product: 0x1C7F,
        path: "mi_01",
        report: 0xEC,
        name: "ROG Bulwark Dock",
        lamp: Some(Lamp { glows: &[Static, Breathing, ColorCycle, Rainbow], reads: Reads::Never, paints: Paints::Dock, ..LAMP }),
        ..BALTEUS
    },
];
const EVA_2: &[Glow] = &[Static, Breathing, ColorCycle, React, Comet, Battery];

/// The Extreme Edition 20 has the same USB number as the Harpe II Ace.
pub(super) const HARPE_2_EXTREME: Model =
    Model { name: "ROG Harpe II Extreme Edition 20 (Wireless)", dpi: (100, 65_000), step: 1, ..HARPE_2_AIR };

const RATES: [&str; 7] = ["125 Hz", "250 Hz", "500 Hz", "1000 Hz", "2000 Hz", "4000 Hz", "8000 Hz"];
const NEW_STAGES: [(i32, [u8; 3]); 4] = [(400, [255, 0, 0]), (800, [128, 0, 255]), (1600, [0, 0, 255]), (3200, [0, 128, 0])];

pub(super) struct Mouse {
    pub model: Model,
    /// The receiver has the add-on for higher polling rates.
    booster: bool,
    zone: (i32, i32),
}

impl Mouse {
    pub fn new(model: Model, booster: bool) -> Self {
        // The Strix Impact III stays at 1000 Hz.
        let model = if booster && model.product != 0x1AD7 { Model { rates: (0, 6), ..model } } else { model };
        Self { model, booster, zone: (5, 1600) }
    }
    fn packet(&self, rest: &[u8]) -> Vec<u8> {
        [&[self.model.report], rest].concat()
    }
    /// Settings that share the command `51 31`.
    fn value(&self, port: &dyn Port, number: u8, bytes: &[u8]) -> bool {
        port.ask(&self.packet(&[&[0x51, 0x31, number, 0x00], bytes].concat()), 3).is_some()
    }
    /// Makes the mouse keep its settings when it is unplugged.
    fn save(&self, port: &dyn Port) {
        let dock = self.model.lamp.is_some_and(|l| l.paints == Paints::Dock);
        port.ask(&self.packet(if dock { &[0x52] } else { &[0x50, 0x03] }), if dock { 2 } else { 3 });
    }
    fn dpi_bytes(&self, dpi: i32) -> [u8; 2] {
        (((dpi - self.model.step) / self.model.step).max(0) as u16).to_le_bytes()
    }
    fn dpi_from(&self, a: &[u8]) -> i32 {
        (u16::from_le_bytes([a[0], a[1]]) as i32 + 1) * self.model.step
    }
    fn set_dpi(&self, port: &dyn Port, gear: &Gear, stage: u8) -> bool {
        let usual = NEW_STAGES[stage as usize % 4];
        let dpi = gear.get(What::Dpi(stage)).unwrap_or(usual.0);
        let mut bytes = self.dpi_bytes(dpi).to_vec();
        if self.model.stage_colors {
            bytes.extend(gear.get(What::StageColor(stage)).map_or(usual.1, unpack));
        }
        self.value(port, stage, &bytes)
    }
    fn stage_and_profile(&self, a: &[u8]) -> (i32, i32) {
        let stage = a[self.model.bytes[3]] as i32 - !self.model.stages_from_0 as i32;
        (stage, a[self.model.bytes[2]] as i32)
    }

    fn glow_code(lamp: &Lamp, glow: Glow) -> u8 {
        let dock = lamp.paints == Paints::Dock;
        match glow {
            Static => 0,
            Breathing => 1,
            ColorCycle if dock => 4,
            Rainbow if dock => 5,
            ColorCycle => 2,
            Rainbow => 3,
            React if lamp.react_is_3 => 3,
            React => 4,
            Comet => 5,
            Battery => 6,
            _ if lamp.off_is_ff => 0xFF,
            _ => 0xF0,
        }
    }
    fn glow_from(lamp: &Lamp, code: u8) -> Glow {
        lamp.glows.iter().copied().find(|g| Self::glow_code(lamp, *g) == code).unwrap_or(Off)
    }
    fn uses(lamp: &Lamp, glow: Glow) -> Uses {
        let mat = lamp.paints == Paints::Mat;
        Uses {
            colors: matches!(glow, Static | Breathing | Comet | React) as usize,
            speed: glow == Rainbow && !matches!(lamp.paints, Paints::Mat | Paints::Dock),
            direction: matches!(glow, Rainbow | Comet) && !mat,
            random: glow == if mat { Breathing } else { Comet },
        }
    }

    fn read_light(&self, port: &dyn Port, gear: &mut Gear, saved: &Saved) {
        let Some(lamp) = self.model.lamp else { return };
        let percent = |level: u8| (level.min(lamp.max) as u32 * 100 / lamp.max as u32) as u8;
        // Mode, brightness, color, then direction, random colors and speed.
        let decode = |a: &[u8], at: [usize; 3], more: usize| {
            let glow = Self::glow_from(&lamp, a[at[0]]);
            let uses = Self::uses(&lamp, glow);
            let pink = lamp.reads == Reads::Pink;
            Light {
                glow,
                brightness: percent(a[at[1]]),
                colors: [[a[at[2]], a[at[2] + 1], a[at[2] + 2]], [0; 3], [0; 3]],
                reverse: uses.direction && a[more] == 1,
                random: uses.random && a[more + 1] == 1,
                speed: match a[more + 2] {
                    9 => Speed::Slow,
                    5 => Speed::Fast,
                    0x3F => if pink { Speed::Fast } else { Speed::Slow },
                    0x8C => if pink { Speed::Slow } else { Speed::Fast },
                    _ => Speed::Medium,
                },
            }
        };
        let all = |zone: u8| port.ask(&self.packet(&[0x12, 0x03, zone]), 3);
        match lamp.reads {
            Reads::Each => {
                for (i, light) in gear.lights.iter_mut().enumerate() {
                    if let Some(a) = all(i as u8) {
                        *light = decode(&a, [5, 6, 7], 11);
                    }
                }
            }
            Reads::Five | Reads::Pink => {
                let Some(a) = all(0) else { return };
                for (light, zone) in gear.lights.iter_mut().zip(lamp.zones) {
                    let zone = *zone as usize;
                    *light = if lamp.reads == Reads::Five {
                        decode(&a, [0, 1, 2].map(|i| 5 + zone * 5 + i), 21)
                    } else {
                        decode(&a, [0, 1, 3].map(|i| 14 + zone * 9 + i), 32)
                    };
                }
            }
            Reads::Mat => {
                let Some(a) = all(0) else { return };
                gear.lights[0] = Light { random: a[5] == 1 && a[8] == 2, ..decode(&a, [5, 7, 10], 13) };
            }
            Reads::Never => gear.lights[0] = saved.light.unwrap_or_default(),
        }
    }
    fn light_packet(&self, lamp: &Lamp, zone: u8, light: &Light) -> Vec<u8> {
        let uses = Self::uses(lamp, light.glow);
        let mode = Self::glow_code(lamp, light.glow);
        let level = ((light.brightness.min(100) as u32 * lamp.max as u32 + 50) / 100) as u8;
        let [r, g, b] = light.colors[0];
        let direction = (uses.direction && light.reverse) as u8;
        let random = (uses.random && light.random) as u8;
        let pick = |slow, medium, fast| if !uses.speed { 0 } else { [slow, medium, fast][Speed::ALL.iter().position(|s| *s == light.speed).unwrap_or(1)] };
        let rainbow = light.glow == Rainbow;
        let bytes = match lamp.paints {
            Paints::Plain => vec![0x51, 0x28, 0, 0, mode, level, r, g, b],
            Paints::Old if rainbow => vec![0x51, 0x28, zone, 0, mode, level, 0xFF, 0, 0, direction, random, pick(0x3F, 0x64, 0x8C)],
            Paints::Old | Paints::Usual => vec![0x51, 0x28, zone, 0, mode, level, r, g, b, direction, random, pick(9, 7, 5)],
            Paints::Pink => vec![0x51, 0x28, zone, 0, mode, level, 0, r, g, b, 0, 0, 0, direction, random, pick(0x8C, 0x64, 0x3F)],
            Paints::Mat => {
                let (speed, pattern) = match light.glow {
                    Static => (0, 0xFF),
                    Breathing => (1, random * 2),
                    Rainbow => (14, 0x71),
                    Comet => (2, 1),
                    _ => (1, 0xFF),
                };
                let mut bytes = vec![0x51, 0x28, 0, 0, mode, speed, level, pattern, 0];
                let rainbow_colors = [
                    0xF5, 0x00, 0xFF, 0x00, 0x06, 0xFF, 0x00, 0xFA, 0xFF, 0x01, 0xFF, 0x00, 0xFF, 0xF6, 0x00, 0xFF, 0x78, 0x07, 0xFF, 0x00, 0x0D,
                ];
                bytes.extend_from_slice(if rainbow { &rainbow_colors } else { &light.colors[0] });
                bytes
            }
            Paints::Dock => {
                let speed = if light.glow == Static { 0xFF } else { 1 };
                let direction = if uses.direction { !light.reverse as u8 } else { 0xFF };
                vec![0x51, 0, 0, 0, mode, level, r, g, b, 0, 0, 0, speed, 0, 0, direction]
            }
        };
        self.packet(&bytes)
    }
}

impl Driver for Mouse {
    fn describe(&self) -> Gear {
        let m = &self.model;
        let mut settings = vec![];
        let mut add = |on: bool, what, value, form| {
            if on {
                settings.push(setting(what, value, form));
            }
        };
        let numbers = |from: i32, to: i32| Form::Choice((from..=to).map(|i| (i, (i + (from == 0) as i32).to_string())).collect());
        let rates = || Form::Choice((m.rates.0..=m.rates.1).map(|r| (r as i32, RATES[r as usize].to_string())).collect());
        let range = |min, max, step, unit| Form::Range { min, max, step, unit };
        add(m.profiles > 1, What::Profile, 0, numbers(0, m.profiles as i32 - 1));
        add(m.pick_stage && m.stages > 1, What::Stage, 0, numbers(0, m.stages as i32 - 1));
        add(m.more_stages, What::Stages, 4, numbers(2, 4));
        for i in 0..m.stages {
            add(true, What::Dpi(i), NEW_STAGES[i as usize].0, range(m.dpi.0, m.dpi.1, m.step, " DPI"));
            add(m.stage_colors, What::StageColor(i), pack(NEW_STAGES[i as usize].1), Form::Color);
        }
        add(m.stages > 0, What::Rate, m.rates.1 as i32, rates());
        add(m.snap.is_some(), What::Snapping, 0, Form::Switch);
        if let Some((most, step)) = m.tuning {
            add(true, What::Tuning, 0, range(-most, most, step, "\u{b0}"));
        }
        add(m.lift_off != LiftOff::None, What::LiftOff, 0, Form::list(&["Low", "High"]));
        add(m.debounce.is_some(), What::Debounce, 2, Form::Choice((2..=7).map(|v| (v, format!("{} ms", 4 + v * 4))).collect()));
        add(m.acceleration, What::Acceleration, 0, range(0, 9, 1, ""));
        add(m.acceleration, What::Deceleration, 0, range(0, 9, 1, ""));
        add(m.motion_sync, What::MotionSync, 0, Form::Switch);
        add(m.zone_mode, What::ZoneMode, 0, Form::Switch);
        add(m.zone_mode, What::ZoneDpi, self.zone.1, range(m.dpi.0, m.dpi.1, m.step, " DPI"));
        add(m.zone_mode, What::ZoneRate, self.zone.0, rates());
        if m.power_off {
            settings.push(power_off());
        }
        if let Some((step, max, _)) = m.low_battery {
            settings.push(setting(What::LowBattery, 0, range(0, max, step, "%")));
        }
        let mut gear = Gear { product: m.product, kind: m.kind, name: m.name.into(), settings, ..Default::default() };
        if let Some(lamp) = m.lamp {
            gear.zones = lamp.zones.iter().map(|z| ["Logo", "Scroll wheel", "Underglow"][*z as usize]).collect();
            gear.lights = vec![Light::default(); lamp.zones.len()];
            gear.glows = lamp.glows.iter().map(|g| (*g, Self::uses(&lamp, *g))).collect();
            (gear.free_zones, gear.brightness_step) = (lamp.free_zones, 100 / lamp.max);
        }
        gear
    }

    fn poll(&mut self, port: &dyn Port, gear: &mut Gear) -> bool {
        let m = &self.model;
        let was = gear.ready;
        gear.ready = true;
        if m.battery {
            let answer = port.ask(&self.packet(&[0x12, 0x07]), 3);
            let charge = answer.map(|a| (a[m.bytes[0]] as u32 * if m.quarters { 25 } else { 1 }, a[10] > 0));
            // Only the receiver answers, with zeros, while the mouse is asleep or off.
            gear.charge = charge.filter(|(p, charging)| *p > 0 || *charging).map(|(p, charging)| Charge { percent: p.min(100) as u8, charging, parts: None });
            gear.ready = gear.charge.is_some();
        }
        if !gear.ready || !was || m.stages == 0 {
            return gear.ready && !was;
        }
        // A button on the mouse can change these.
        port.ask(&self.packet(&[0x12, 0x00]), 4).is_some_and(|a| {
            let (stage, profile) = self.stage_and_profile(&a);
            gear.get(What::Profile).is_some_and(|p| p != profile) || gear.get(What::Stage).is_some_and(|s| s != stage)
        })
    }

    fn read(&mut self, port: &dyn Port, gear: &mut Gear, saved: &Saved) {
        let m = self.model;
        let mut r = Reading::of(self.describe());
        let ask = |rest: &[u8], same| port.ask(&self.packet(rest), same);
        let mut stages = m.stages;
        if m.stages > 0 && let Some(a) = ask(&[0x12, 0x00], 4) {
            let (stage, profile) = self.stage_and_profile(&a);
            r.put(What::Profile, profile);
            r.put(What::Stage, stage);
            if m.more_stages && (2..=4).contains(&a[19]) {
                r.put(What::Stages, a[19] as i32);
                stages = a[19];
            }
        }
        if m.stages > 0 && let Some(a) = ask(&[0x12, 0x04, 0x00], 4) {
            let raw = a[m.rate.0];
            // With the add-on, the rate over the air is in the upper half.
            r.put(What::Rate, if self.booster && raw >> 4 > 0 { raw >> 4 } else { raw & 7 } as i32);
            if let Some(Place(at, _)) = m.snap {
                r.put(What::Snapping, (a[at] == 1) as i32);
                r.put(What::Tuning, i16::from_le_bytes([a[19], a[20]]) as i32);
            }
            if let Some(Place(at, _)) = m.debounce {
                r.put(What::Debounce, a[at].clamp(2, 7) as i32);
            }
            if !m.two_axes {
                (0..stages).for_each(|i| r.put(What::Dpi(i), self.dpi_from(&a[5 + i as usize * 2..])));
            }
        }
        if m.two_axes && let Some(a) = ask(&[0x12, 0x04, 0x02], 4) {
            (0..stages).for_each(|i| r.put(What::Dpi(i), self.dpi_from(&a[5 + i as usize * 4..])));
        }
        if m.stage_colors && let Some(a) = ask(&[0x12, 0x04, 0x03], 4) {
            for i in 0..stages {
                let at = 5 + i as usize * 3;
                r.put(What::StageColor(i), pack([a[at], a[at + 1], a[at + 2]]));
            }
        }
        if m.lift_off != LiftOff::None && let Some(a) = ask(&[0x12, 0x06], 3) {
            r.put(What::LiftOff, a[if m.lift_off == LiftOff::Old { 5 } else { 8 }] as i32);
        }
        if m.acceleration && let Some(a) = ask(&[0x12, 0x04, 0x01], 4) {
            r.put(What::Acceleration, a[5] as i32);
            r.put(What::Deceleration, a[7] as i32);
        }
        if m.motion_sync && let Some(a) = ask(&[0x12, 0x04, 0x04], 4) {
            r.put(What::MotionSync, (a[5] == 1) as i32);
        }
        if (m.power_off || m.low_battery.is_some()) && let Some(a) = ask(&[0x12, 0x07], 3) {
            r.put(What::PowerOff, a[m.bytes[1]] as i32);
            if let Some((_, _, unit)) = m.low_battery {
                r.put(What::LowBattery, a[7] as i32 * unit);
            }
        }
        let mut zone = None;
        if m.zone_mode && let Some(a) = ask(&[0x12, 0x14], 3) {
            r.put(What::ZoneMode, (a[5] == 1) as i32);
            if a[5] == 1 {
                r.put(What::ZoneRate, a[6] as i32);
                r.put(What::ZoneDpi, self.dpi_from(&a[7..]));
                zone = Some((a[6] as i32, self.dpi_from(&a[7..])));
            }
        }
        self.zone = zone.unwrap_or(self.zone);
        gear.settings = r.done();
        self.read_light(port, gear, saved);
    }

    fn set(&mut self, port: &dyn Port, gear: &Gear, what: What) -> bool {
        let m = self.model;
        let Some(v) = gear.get(what) else { return false };
        let place = |place: Option<Place>| place.map_or(0, |p| p.1);
        let done = match what {
            What::Profile => port.ask(&self.packet(&[0x50, 0x02, v as u8]), 3).is_some(),
            What::Stage => self.value(port, 0x09, &[(v + !m.stages_from_0 as i32) as u8]),
            What::Stages => {
                let done = self.value(port, 0x0A, &[v as u8]);
                (0..v as u8).for_each(|i| _ = self.set_dpi(port, gear, i));
                done
            }
            What::Dpi(i) | What::StageColor(i) => self.set_dpi(port, gear, i),
            What::Rate => self.value(port, m.rate.1, &[v as u8]),
            What::Snapping => self.value(port, place(m.snap), &[v as u8]),
            What::Debounce => self.value(port, place(m.debounce), &[v as u8]),
            What::Tuning => self.value(port, 0x0B, &(v as i16).to_le_bytes()),
            What::Acceleration => self.value(port, 0x07, &[v as u8]),
            What::Deceleration => self.value(port, 0x08, &[v as u8]),
            What::MotionSync => self.value(port, 0x12, &[v as u8]),
            What::LiftOff => {
                let bytes = if m.lift_off == LiftOff::Old { vec![0x51, 0x35, 0, 0, v as u8] } else { vec![0x51, 0x35, 0xFF, 0, 0xFF, v as u8] };
                port.ask(&self.packet(&bytes), 3).is_some()
            }
            What::ZoneMode | What::ZoneRate | What::ZoneDpi => {
                self.zone = (gear.get(What::ZoneRate).unwrap_or(self.zone.0), gear.get(What::ZoneDpi).unwrap_or(self.zone.1));
                let [low, high] = self.dpi_bytes(self.zone.1);
                port.ask(&self.packet(&[0x51, 0x44, 0, 0, gear.on(What::ZoneMode), self.zone.0 as u8, low, high]), 3).is_some()
            }
            What::PowerOff | What::LowBattery => {
                let unit = m.low_battery.map_or(1, |l| l.2);
                let low = gear.get(What::LowBattery).unwrap_or(0) / unit;
                let off = gear.get(What::PowerOff).unwrap_or(255);
                port.ask(&self.packet(&[0x51, 0x37, 0, 0, off as u8, 0, low as u8]), 3).is_some()
            }
            _ => return false,
        };
        self.save(port);
        done
    }

    fn light(&mut self, port: &dyn Port, _: &Gear, zone: Option<usize>, light: &Light) -> bool {
        let Some(lamp) = self.model.lamp else { return false };
        // 3 is all zones.
        let zone = zone.and_then(|z| lamp.zones.get(z)).copied().unwrap_or(3);
        let done = port.ask(&self.light_packet(&lamp, zone, light), 3).is_some();
        self.save(port);
        done
    }
}

#[cfg(test)]
mod tests {
    use super::{super::link::fake::Fake, *};

    fn mouse(product: u16, paired: bool) -> Mouse {
        Mouse::new(*MODELS.iter().find(|m| m.product == product && m.paired == paired).unwrap(), false)
    }

    #[test]
    fn no_model_is_listed_twice() {
        for (i, a) in MODELS.iter().enumerate() {
            assert!(!a.name.is_empty() && a.product != 0);
            assert!(MODELS[..i].iter().all(|b| (a.product, a.paired) != (b.product, b.paired)), "{}", a.name);
            assert!(!crate::aura::is_built_in(a.product, a.name), "{}", a.name);
            assert_eq!((a.path == AIR, a.report == 3), (a.paired || a.product == 0x1AD0, a.path == AIR), "{}", a.name);
        }
    }

    #[test]
    fn reads_and_sets_the_strix_impact_iii_wireless() {
        // Behind the shared receiver, so every packet starts with 3.
        let port = Fake::default()
            .with(&[3, 0x12, 0x07], &[(5, 85), (6, 2), (7, 20), (10, 0)])
            .with(&[3, 0x12, 0x00], &[(11, 1), (12, 3)])
            .with(&[3, 0x12, 0x04, 0x00], &[(13, 3), (17, 1), (19, 0xF6), (20, 0xFF)])
            .with(&[3, 0x12, 0x04, 0x02], &[(5, 7), (9, 15), (13, 31), (17, 0xCF), (18, 2)])
            .with(&[3, 0x12, 0x04, 0x03], &[(5, 255), (9, 200)])
            .with(&[3, 0x12, 0x06], &[(8, 1)])
            .with(&[3, 0x12, 0x03], &[(5, 1), (6, 40), (7, 9), (8, 8), (9, 7)]);
        let mut m = mouse(0x1AD7, true);
        let mut gear = m.describe();
        assert!(m.poll(&port, &mut gear) && gear.ready);
        assert_eq!(gear.charge, Some(Charge { percent: 85, charging: false, parts: None }));
        m.read(&port, &mut gear, &Saved::default());
        let get = |w| gear.get(w).unwrap();
        assert_eq!((get(What::Profile), get(What::Stage), get(What::Rate)), (1, 2, 3));
        assert_eq!([0, 1, 2, 3].map(|i| get(What::Dpi(i))), [400, 800, 1600, 36_000]);
        assert_eq!((get(What::StageColor(0)), get(What::StageColor(1))), (0xFF0000, 0x00C800));
        assert_eq!((get(What::Snapping), get(What::Tuning), get(What::LiftOff)), (1, -10, 1));
        assert_eq!((get(What::PowerOff), get(What::LowBattery)), (2, 20));
        assert!(gear.get(What::Debounce).is_none(), "it has no such setting");
        assert_eq!((gear.lights[0].glow, gear.lights[0].brightness, gear.lights[0].colors[0]), (Glow::Breathing, 40, [9, 8, 7]));
        assert!(!m.poll(&port, &mut gear), "nothing changed");
        port.changes();

        let mut set = |what, value| {
            assert!(gear.change(what, value) && m.set(&port, &gear, what));
            let mut sent = port.changes();
            assert_eq!(sent.pop(), Some(vec![3, 0x50, 0x03]), "it keeps the change");
            sent
        };
        assert_eq!(set(What::Profile, 4), [[3, 0x50, 0x02, 4]]);
        assert_eq!(set(What::Stage, 0), [[3, 0x51, 0x31, 9, 0, 1]]);
        assert_eq!(set(What::Rate, 0), [[3, 0x51, 0x31, 4, 0, 0]]);
        assert_eq!(set(What::Dpi(1), 36_000), [[3, 0x51, 0x31, 1, 0, 0xCF, 2, 0, 200, 0]]);
        assert_eq!(set(What::Tuning, -5), [[3, 0x51, 0x31, 0x0B, 0, 0xFB, 0xFF]]);
        assert_eq!(set(What::PowerOff, 255), [[3, 0x51, 0x37, 0, 0, 255, 0, 20]]);
        assert_eq!(set(What::LiftOff, 0), [[3, 0x51, 0x35, 0xFF, 0, 0xFF, 0]]);
        let light = Light { colors: [[1, 2, 3], [0; 3], [0; 3]], brightness: 60, ..Default::default() };
        assert!(m.light(&port, &gear, Some(0), &light));
        assert_eq!(port.changes()[0], [3, 0x51, 0x28, 1, 0, 0, 60, 1, 2, 3, 0, 0, 0]);
        assert!(m.light(&port, &gear, None, &Light { glow: Glow::Off, ..light }));
        assert_eq!(port.changes()[0][..7], [3, 0x51, 0x28, 3, 0, 0xF0, 60]);
    }

    #[test]
    fn a_sleeping_mouse_is_not_ready() {
        let port = Fake::default().with(&[3, 0x12, 0x07], &[]);
        let mut m = mouse(0x1AD7, true);
        let mut gear = m.describe();
        assert!(!m.poll(&port, &mut gear) && !gear.ready && gear.charge.is_none());
        // Without a battery there is nothing to be asleep.
        let mut wired = mouse(0x1A88, false);
        let mut gear = wired.describe();
        assert!(wired.poll(&port, &mut gear) && gear.ready);
    }

    #[test]
    fn older_mice_use_other_places_and_units() {
        let port = Fake::default()
            .with(&[0, 0x12, 0x07], &[(5, 3), (7, 1), (6, 0xFF)])
            .with(&[0, 0x12, 0x03], &[(5, 0), (6, 4), (7, 1), (10, 3), (11, 2), (12, 5), (21, 1), (23, 5)]);
        let mut m = mouse(0x18E5, false); // Chakram
        let mut gear = m.describe();
        m.poll(&port, &mut gear);
        m.read(&port, &mut gear, &Saved::default());
        assert_eq!((gear.charge.unwrap().percent, gear.get(What::LowBattery)), (75, Some(25)));
        assert_eq!((gear.lights[0].brightness, gear.lights[0].colors[0][0]), (100, 1));
        assert_eq!((gear.lights[1].glow, gear.lights[1].brightness, gear.lights[1].speed, gear.lights[1].reverse), (Glow::Rainbow, 50, Speed::Fast, true));
        port.changes();
        gear.change(What::LowBattery, 50);
        m.set(&port, &gear, What::LowBattery);
        assert_eq!(port.changes()[0], [0, 0x51, 0x37, 0, 0, 255, 0, 2]);

        let mut m = mouse(0x1898, false); // TUF M5
        let port = Fake::default().with(&[0, 0x12, 0x04, 0x00], &[(5, 15), (7, 31), (9, 2), (11, 5), (13, 1)]);
        let mut gear = m.describe();
        m.read(&port, &mut gear, &Saved::default());
        assert_eq!([What::Dpi(0), What::Dpi(1), What::Rate, What::Debounce, What::Snapping].map(|w| gear.get(w)), [1600, 3200, 2, 5, 1].map(Some));
        port.changes();
        for (what, value, number) in [(What::Rate, 3, 2), (What::Snapping, 0, 4), (What::Debounce, 2, 3)] {
            gear.change(what, value);
            m.set(&port, &gear, what);
            assert_eq!(port.changes()[0], [0, 0x51, 0x31, number, 0, value as u8]);
        }
        let react = Light { glow: Glow::React, brightness: 50, ..Default::default() };
        m.light(&port, &gear, None, &react);
        assert_eq!(port.changes()[0][..7], [0, 0x51, 0x28, 3, 0, 3, 2]);
    }

    #[test]
    fn more_stages_get_usual_values() {
        let port = Fake::default()
            .with(&[3, 0x12, 0x00], &[(12, 1), (19, 2)])
            .with(&[3, 0x12, 0x04, 0x02], &[(5, 7), (9, 15)])
            .with(&[3, 0x12, 0x04, 0x03], &[]);
        let mut m = mouse(0x1B65, true);
        let mut gear = m.describe();
        m.read(&port, &mut gear, &Saved::default());
        assert!(gear.get(What::Dpi(1)).is_some() && gear.get(What::Dpi(2)).is_none(), "only the stages in use are shown");
        port.changes();
        gear.change(What::Stages, 3);
        assert!(m.set(&port, &gear, What::Stages));
        let sent = port.changes();
        assert_eq!(sent[0], [3, 0x51, 0x31, 0x0A, 0, 3]);
        assert_eq!(sent[3], [3, 0x51, 0x31, 2, 0, 31, 0, 0, 0, 255]);
    }

    #[test]
    fn the_receiver_add_on_brings_faster_rates() {
        let model = *MODELS.iter().find(|m| m.product == 0x1A94 && m.paired).unwrap();
        let mut m = Mouse::new(model, true);
        let port = Fake::default().with(&[3, 0x12, 0x04, 0x00], &[(13, 0x53)]);
        let mut gear = m.describe();
        m.read(&port, &mut gear, &Saved::default());
        assert_eq!(gear.get(What::Rate), Some(5));
        assert!(!mouse(0x1A94, true).describe().change(What::Rate, 6));
    }

    #[test]
    fn mats_and_docks_have_their_own_light_packets() {
        let port = Fake::default();
        let light = Light { colors: [[1, 2, 3], [0; 3], [0; 3]], ..Default::default() };
        let sent = |product, light: &Light| {
            let mut m = mouse(product, false);
            let gear = m.describe();
            assert_eq!((gear.kind, gear.settings.len()), (Kind::Mat, 0));
            m.light(&port, &gear, None, light);
            port.changes()
        };
        assert_eq!(sent(0x1890, &light), [vec![0xEE, 0x51, 0x28, 0, 0, 0, 0, 4, 0xFF, 0, 1, 2, 3], vec![0xEE, 0x50, 0x03]]);
        assert_eq!(sent(0x1890, &Light { glow: Glow::Rainbow, ..light })[0].len(), 31);
        assert_eq!(sent(0x1C7F, &light), [vec![0xEC, 0x51, 0, 0, 0, 0, 100, 1, 2, 3, 0, 0, 0, 0xFF, 0, 0, 0xFF], vec![0xEC, 0x52]]);
    }

    #[test]
    fn every_model_reads_and_takes_all_it_lists() {
        for model in MODELS.iter().chain([&HARPE_2_EXTREME]) {
            let mut m = Mouse::new(*model, false);
            let r = model.report;
            let port = Fake::default().with(&[r, 0x12], &[(5, 1), (7, 1), (10, 1), (19, 4)]);
            let mut gear = m.describe();
            let all = gear.settings.len();
            assert!(m.poll(&port, &mut gear), "{}", model.name);
            m.read(&port, &mut gear, &Saved::default());
            assert_eq!(gear.settings.len(), all, "{}", model.name);
            for s in gear.settings.clone() {
                assert!(gear.change(s.what, s.value) && m.set(&port, &gear, s.what), "{} {:?}", model.name, s.what);
            }
            for (glow, _) in gear.glows.clone() {
                assert!(m.light(&port, &gear, None, &Light { glow, ..Default::default() }), "{} {glow:?}", model.name);
            }
        }
    }
}
