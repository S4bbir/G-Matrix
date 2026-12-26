//! Direct colors for the keyboard and light bar.
//!
//! Newer keyboards have a standard "LampArray" interface. While an app controls it, the keyboard
//! ignores its own effects, so control must be handed back before one is chosen.
use crate::{Result, aura, hid::{self, Device}};

const LIGHTING_PAGE: u16 = 0x59;
/// How many lamps fit in one report.
const BATCH: usize = 8;
const LAMP_REPORT: usize = 51;

/// Four colors, from the left of the laptop to the right.
pub type Colors = [[u8; 3]; 4];

struct Lamps {
    device: Device,
    /// Report numbers start after this one.
    base: u8,
    /// Where each lamp is, from 0 (left) to 1 (right).
    places: Vec<f32>,
    /// Which lamps are keys. The rest is the light bar.
    keys: Vec<bool>,
}

impl Lamps {
    fn open(devices: &[hid::Info]) -> Option<Self> {
        let info = devices.iter().find(|d| d.usage_page == LIGHTING_PAGE && d.usage == 1 && d.feature_len >= LAMP_REPORT)?;
        let device = Device::open(info).ok()?;
        for base in [0, 64] {
            let Ok(about) = device.get_feature(base + 1) else { continue };
            let count = u16::from_le_bytes([about[1], about[2]]);
            if !(1..=512).contains(&count) {
                continue;
            }
            let lamps: Option<Vec<(i32, bool)>> = (0..count)
                .map(|i| {
                    let [low, high] = i.to_le_bytes();
                    device.set_feature(&[base + 2, low, high]).ok()?;
                    let lamp = device.get_feature(base + 3).ok()?;
                    let number = |at: usize| i32::from_le_bytes([lamp[at], lamp[at + 1], lamp[at + 2], lamp[at + 3]]);
                    // Purpose bit 0 marks keys; the rest is the light bar.
                    Some((number(3), number(19) & 1 == 1))
                })
                .collect();
            let lamps = lamps?;
            return Some(Self { device, base, places: places(&lamps), keys: lamps.iter().map(|l| l.1).collect() });
        }
        None
    }

    fn take(&self) -> Result<()> {
        self.device.set_feature(&[self.base + 6, 1])?;
        self.device.set_feature(&[self.base + 6, 0])
    }

    fn show(&self, colors: &Colors, on: [bool; 2]) -> Result<()> {
        let all: Vec<[u8; 3]> = self.places.iter().zip(&self.keys).map(|(place, keys)| if on[!keys as usize] { color_at(colors, *place) } else { [0; 3] }).collect();
        update_packets(self.base, &all).iter().try_for_each(|p| self.device.set_feature(p))
    }
}

/// Spreads each group of lamps over the full width.
fn places(lamps: &[(i32, bool)]) -> Vec<f32> {
    lamps
        .iter()
        .map(|(x, keys)| {
            let group = lamps.iter().filter(|l| l.1 == *keys).map(|l| l.0);
            let (low, high) = (group.clone().min().unwrap_or(0), group.max().unwrap_or(0));
            if high > low { (x - low) as f32 / (high - low) as f32 } else { 0.5 }
        })
        .collect()
}

pub fn mix(a: [u8; 3], b: [u8; 3], share: f32) -> [u8; 3] {
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * share).round() as u8)
}

fn color_at(colors: &Colors, place: f32) -> [u8; 3] {
    let at = place.clamp(0.0, 1.0) * 3.0;
    let left = (at as usize).min(2);
    mix(colors[left], colors[left + 1], at - left as f32)
}

fn update_packets(base: u8, colors: &[[u8; 3]]) -> Vec<Vec<u8>> {
    let groups = colors.len().div_ceil(BATCH);
    colors
        .chunks(BATCH)
        .enumerate()
        .map(|(g, group)| {
            let mut packet = vec![0; LAMP_REPORT];
            // The last report makes the new colors visible.
            packet[..3].copy_from_slice(&[base + 4, group.len() as u8, (g + 1 == groups) as u8]);
            for (i, color) in group.iter().enumerate() {
                packet[3 + i * 2..5 + i * 2].copy_from_slice(&((g * BATCH + i) as u16).to_le_bytes());
                packet[19 + i * 4..23 + i * 4].copy_from_slice(&[color[0], color[1], color[2], 0xFF]);
            }
            packet
        })
        .collect()
}

/// The lights under GMatrix's own control, until `release`.
pub struct Canvas {
    lamps: Option<Lamps>,
}

impl Canvas {
    /// How long a keyboard needs between colors. Those without lamps are slower.
    pub fn pace_ms(&self) -> u64 {
        if self.lamps.is_some() { 0 } else { 100 }
    }
    pub fn open() -> Result<Self> {
        let devices = hid::asus_devices();
        let lamps = Lamps::open(&devices);
        if let Some(lamps) = &lamps {
            aura::lamps_on()?;
            lamps.take()?;
        }
        Ok(Self { lamps })
    }
    /// `on` says whether the keyboard and the other lights may shine.
    pub fn show(&self, colors: &Colors, on: [bool; 2]) -> Result<()> {
        match &self.lamps {
            Some(lamps) => lamps.show(colors, on),
            None => aura::show(if on[0] { *colors } else { [[0; 3]; 4] }),
        }
    }
}

/// Lets the keyboard run its own effects again. Also undoes an app that was stopped while in control.
pub fn release() -> Result<()> {
    if let Some(lamps) = Lamps::open(&hid::asus_devices()) {
        lamps.device.set_feature(&[lamps.base + 6, 1])?;
        aura::lamps_off()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lamps_are_spread_per_group() {
        // The layout a ROG Strix G614PH reports: four key zones, then the ends of the light bar.
        let lamps = [(65, true), (140, true), (214, true), (289, true), (354, false), (0, false), (354, false), (0, false)];
        let p = places(&lamps);
        assert_eq!((p[0], p[3], p[4], p[5]), (0.0, 1.0, 1.0, 0.0));
        assert!((p[1] - 1.0 / 3.0).abs() < 0.01);
        assert_eq!(places(&[(7, true)]), [0.5]);
    }

    #[test]
    fn updates_follow_the_hid_layout() {
        let colors = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [9, 8, 7]];
        let p = update_packets(0, &[0.0, 1.0].map(|place| color_at(&colors, place)));
        assert_eq!((p.len(), p[0].len()), (1, 51));
        assert_eq!(p[0][..7], [4, 2, 1, 0, 0, 1, 0]);
        assert_eq!(p[0][19..27], [255, 0, 0, 255, 9, 8, 7, 255]);
        let p = update_packets(64, &[[0; 3]; 10]);
        assert_eq!((p[0][..3].to_vec(), p[1][..5].to_vec()), (vec![68, 8, 0], vec![68, 2, 1, 8, 0]));
    }
}
