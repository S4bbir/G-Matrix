//! How much of the laptop's memory an AMD processor's own graphics get. Changes need a restart.
use crate::{Result, acpi::{Acpi, id}};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Choice {
    /// 0 lets the laptop decide.
    pub megabytes: u32,
    code: u32,
}
impl Choice {
    pub fn name(&self) -> String {
        match self.megabytes {
            0 => "Automatic".into(),
            m if m % 1024 == 0 => format!("{} GB", m / 1024),
            m => format!("{m} MB"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct GraphicsMemory {
    device: u32,
    pub choices: Vec<Choice>,
    /// The choice in use, if the firmware tells.
    pub current: Option<usize>,
}

pub fn read(acpi: &dyn Acpi) -> Option<GraphicsMemory> {
    listed(acpi).or_else(|| fixed(acpi))
}
pub fn set(acpi: &dyn Acpi, memory: &GraphicsMemory, choice: usize) -> Result<()> {
    acpi.set(memory.device, memory.choices.get(choice).ok_or("This laptop does not have that size.")?.code)
}

/// The firmware lists its own sizes: a status word, the size in use, then 16 bits for each size.
fn listed(acpi: &dyn Acpi) -> Option<GraphicsMemory> {
    let raw = acpi.read_long(id::GRAPHICS_MEMORY).ok()?;
    let word = |at: usize| u32::from_le_bytes([raw[at], raw[at + 1], raw[at + 2], raw[at + 3]]);
    let status = word(0);
    let count = (status as usize & 0xFFFF).min(29);
    if status & 0x1_0000 == 0 || status & 0x8_0000 != 0 || count < 2 {
        return None;
    }
    let unit = if status & 0x2_0000 != 0 { 512 } else { 1 };
    let sizes = (1..count).map(|i| u16::from_le_bytes([raw[6 + i * 2], raw[7 + i * 2]]) as u32);
    let choices: Vec<Choice> = std::iter::once(0).chain(sizes).map(|code| Choice { megabytes: code * unit, code }).collect();
    let current = Some(word(4)).filter(|now| *now != 0).and_then(|now| choices.iter().position(|c| c.code == now));
    Some(GraphicsMemory { device: id::GRAPHICS_MEMORY, choices, current })
}

/// Handhelds have this list instead.
fn fixed(acpi: &dyn Acpi) -> Option<GraphicsMemory> {
    let now = acpi.value(id::GRAPHICS_MEMORY_OLD)? as u32;
    let choices: Vec<Choice> = [0, 2, 3, 4, 5, 7, 8, 9, 6]
        .into_iter()
        .enumerate()
        .map(|(gigabytes, code)| Choice { megabytes: gigabytes as u32 * 1024, code: if gigabytes == 0 { 0 } else { 0x100 | code } })
        .collect();
    let current = choices.iter().position(|c| c.code == now);
    Some(GraphicsMemory { device: id::GRAPHICS_MEMORY_OLD, choices, current })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::acpi::fake::Fake;

    #[test]
    fn sizes_come_from_the_firmware() {
        // What a ROG Strix G614PH answers.
        let mut raw = [0; 64];
        raw[..18].copy_from_slice(&[6, 0, 3, 0, 2, 0, 0, 0, 2, 0, 4, 0, 6, 0, 8, 0, 16, 0]);
        let mut fake = Fake::default();
        assert_eq!(read(&fake), None);
        fake.long.insert(id::GRAPHICS_MEMORY, raw);
        let memory = read(&fake).unwrap();
        let names: Vec<String> = memory.choices.iter().map(Choice::name).collect();
        assert_eq!(names, ["Automatic", "1 GB", "2 GB", "3 GB", "4 GB", "8 GB"]);
        assert_eq!(memory.current, Some(1));
        set(&fake, &memory, 4).unwrap();
        assert!(set(&fake, &memory, 9).is_err());
        assert_eq!(fake.written(), [(id::GRAPHICS_MEMORY, vec![8, 0, 0, 0])]);
        raw[2] = 0x0B;
        fake.long.insert(id::GRAPHICS_MEMORY, raw);
        assert_eq!(read(&fake), None, "the firmware can lock the setting");
    }

    #[test]
    fn handhelds_have_fixed_sizes() {
        let memory = read(&Fake::with(&[(id::GRAPHICS_MEMORY_OLD, 0x105)])).unwrap();
        assert_eq!((memory.current, memory.choices.len()), (Some(4), 9));
    }
}
