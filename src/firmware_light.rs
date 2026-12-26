//! Keyboard light that is set through the firmware: TUF Gaming, and Zenbook, Vivobook and ProArt.
use crate::{Result, acpi::{Acpi, id}, aura::{Effect, Lighting, States}};

/// What the firmware says it can light.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Found {
    pub color: bool,
    pub level: bool,
}

pub fn find(acpi: &dyn Acpi) -> Found {
    Found {
        color: acpi.value(id::LIGHT_COLOR).or_else(|| acpi.value(id::LIGHT_COLOR_2)).is_some(),
        level: acpi.value(id::LIGHT_LEVEL).is_some(),
    }
}

const SHOW: u8 = 0xB3;
const STORE: u8 = 0xB4;

fn color_payload(what: u8, code: u8, color: [u8; 3], speed: u8) -> [u8; 6] {
    [what, code, color[0], color[1], color[2], speed]
}

/// Boot, awake, sleep and shut down, from the lowest bits of the third byte up.
fn states_word(s: States, store: bool) -> u32 {
    let flags = [(s.boot, 0x03), (s.awake, 0x0C), (s.sleep, 0x30), (s.shutdown, 0xC0)];
    let flags = flags.iter().filter(|(on, _)| *on).fold(0, |all, (_, bits)| all | bits);
    0xBD | (store as u32) << 8 | flags << 16
}

pub fn set_level(acpi: &dyn Acpi, level: u8) -> Result<()> {
    acpi.set(id::LIGHT_LEVEL, 0x80 | level.min(3) as u32)
}

/// Shows a color without storing it.
pub fn show(acpi: &dyn Acpi, color: [u8; 3]) -> Result<()> {
    let send = |device, what| acpi.write(device, &color_payload(what, 0, color, 0));
    send(id::LIGHT_COLOR, SHOW).or_else(|_| send(id::LIGHT_COLOR, STORE)).or_else(|_| send(id::LIGHT_COLOR_2, SHOW))
}

fn store(acpi: &dyn Acpi, code: u8, color: [u8; 3], speed: u8) -> Result<()> {
    let send = |device, what| acpi.write(device, &color_payload(what, code, color, speed));
    // Newer models have a second control, which wants to be shown a color before it stores it.
    send(id::LIGHT_COLOR, STORE).or_else(|_| {
        let _ = send(id::LIGHT_COLOR_2, SHOW);
        send(id::LIGHT_COLOR_2, STORE)
    })
}

/// Sets states, brightness and, where the keyboard has colors, an effect it runs itself.
pub fn apply(acpi: &dyn Acpi, light: &Lighting, colors: bool, store_states: bool) -> Result<()> {
    // Not every model has states, and the light works without them.
    if acpi.set(id::LIGHT_STATES, states_word(light.states, store_states)).is_err() && store_states {
        let _ = acpi.set(id::LIGHT_STATES, states_word(light.states, false));
    }
    let color = match light.effect {
        _ if !colors || light.effect.is_live() => Ok(()),
        Effect::Dark => store(acpi, 0, [0; 3], 0),
        effect => store(acpi, effect.code(), light.colors[0], light.speed.code()),
    };
    let level = set_level(acpi, light.brightness);
    if colors { color.and(level) } else { level }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::acpi::fake::Fake;

    #[test]
    fn a_tuf_keyboard_is_lit_through_the_firmware() {
        let fake = Fake::with(&[(id::LIGHT_COLOR, 0), (id::LIGHT_LEVEL, 0)]);
        assert_eq!(find(&fake), Found { color: true, level: true });
        let light = Lighting { effect: Effect::Strobe, brightness: 3, colors: [[1, 2, 3]; 4], ..Default::default() };
        apply(&fake, &light, true, true).unwrap();
        assert_eq!(
            fake.written(),
            [
                (id::LIGHT_STATES, vec![0xBD, 1, 0xFF, 0]),
                (id::LIGHT_COLOR, vec![0xB4, 10, 1, 2, 3, 0xEB]),
                (id::LIGHT_LEVEL, vec![0x83, 0, 0, 0]),
            ]
        );
    }

    #[test]
    fn the_second_color_control_is_used_when_the_first_refuses() {
        let fake = Fake { refuses: vec![id::LIGHT_COLOR], ..Default::default() };
        show(&fake, [9, 8, 7]).unwrap();
        assert_eq!(fake.written(), [(id::LIGHT_COLOR_2, vec![0xB3, 0, 9, 8, 7, 0])]);
        store(&fake, 0, [9, 8, 7], 0).unwrap();
        assert_eq!(fake.written()[1..], [(id::LIGHT_COLOR_2, vec![0xB3, 0, 9, 8, 7, 0]), (id::LIGHT_COLOR_2, vec![0xB4, 0, 9, 8, 7, 0])]);
    }

    #[test]
    fn a_zenbook_only_gets_a_level() {
        let fake = Fake { refuses: vec![id::LIGHT_STATES], ..Default::default() };
        apply(&fake, &Lighting { brightness: 1, ..Default::default() }, false, true).unwrap();
        assert_eq!(fake.written(), [(id::LIGHT_LEVEL, vec![0x81, 0, 0, 0])]);
    }
}
