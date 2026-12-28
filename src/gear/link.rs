//! Questions and answers over USB.
use crate::hid::{self, Device};
use std::time::Duration;

pub trait Port: Send {
    /// Sends a packet and returns the answer that starts with the same bytes after the report number.
    /// `same` is how many of the first bytes have to match. `None` if it refused or stayed silent.
    fn ask(&self, packet: &[u8], same: usize) -> Option<Vec<u8>>;
    /// Sends without waiting for an answer.
    fn tell(&self, packet: &[u8]) -> bool;
}

/// How a kind of device talks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Manner {
    /// Milliseconds to wait for an answer.
    pub wait: u32,
    pub tries: u8,
    /// Any answer that is not a refusal counts.
    pub easy: bool,
    /// Over feature reports.
    pub features: bool,
}
impl Manner {
    pub const MOUSE: Self = Self { wait: 300, tries: 3, easy: false, features: false };
    pub const KEYBOARD: Self = Self { wait: 300, tries: 1, easy: true, features: false };
    pub const HEADSET: Self = Self { wait: 1000, tries: 1, easy: false, features: false };
}

pub struct Usb {
    device: Device,
    manner: Manner,
}
impl Usb {
    pub fn open(info: &hid::Info, manner: Manner) -> crate::Result<Self> {
        Ok(Self { device: Device::open(info)?, manner })
    }
}

/// What to make of a report that arrived after a question.
#[derive(Debug, PartialEq)]
enum Answer {
    Good,
    Refused,
    /// Something else, such as a button that was pressed meanwhile.
    Other,
}
fn judge(asked: &[u8], got: &[u8], same: usize) -> Answer {
    match () {
        _ if got.len() < 6 => Answer::Other,
        _ if got[1..3] == [0xFF, 0xAA] => Answer::Refused,
        // A receiver whose mouse is asleep.
        _ if got[1..4] == [0; 3] => Answer::Refused,
        _ if (0..same).all(|i| got[i] == asked.get(i).copied().unwrap_or(0)) => Answer::Good,
        _ => Answer::Other,
    }
}

impl Port for Usb {
    fn ask(&self, packet: &[u8], same: usize) -> Option<Vec<u8>> {
        let (d, m) = (&self.device, self.manner);
        // Short answers read as zeros.
        let fill = |mut report: Vec<u8>| {
            report.resize(report.len().max(65), 0);
            report
        };
        if m.features {
            d.set_feature(packet).ok()?;
            std::thread::sleep(Duration::from_millis(35));
            return d.get_feature(packet[0]).ok().map(fill);
        }
        for _ in 0..m.tries {
            // Old reports would be taken for the answer.
            for _ in 0..16 {
                if d.read(0).ok()?.is_empty() {
                    break;
                }
            }
            d.write(packet).ok()?;
            let mut other = None;
            for turn in 0..12 {
                let got = d.read(if m.easy && turn > 0 { 50 } else { m.wait }).ok()?;
                if got.is_empty() {
                    break;
                }
                match judge(packet, &got, same) {
                    Answer::Good => return Some(fill(got)),
                    Answer::Refused => return None,
                    Answer::Other => other = Some(got),
                }
            }
            if m.easy && other.is_some() {
                return other.map(fill);
            }
        }
        None
    }

    fn tell(&self, packet: &[u8]) -> bool {
        self.device.write(packet).is_ok()
    }
}

/// The interface an accessory is controlled through.
/// `path` is a part of its address, such as "mi_00"; without one the size decides.
pub fn interface<'a>(devices: &'a [hid::Info], product: u16, path: Option<&str>, size: usize) -> Option<&'a hid::Info> {
    let mine = devices.iter().filter(|d| d.product == product && d.output_len > 0);
    let fits = mine.filter(|d| match path {
        Some(path) => d.path.to_ascii_lowercase().contains(path),
        None => d.output_len >= size.min(64),
    });
    // One part of the address can cover several interfaces; ASUS's own has a page of its own.
    fits.min_by_key(|d| (d.usage_page < 0xFF00, d.usage_page != 0xFF00 && path.is_none()))
}

#[cfg(test)]
pub mod fake {
    use super::Port;
    use std::sync::{Arc, Mutex};

    pub type Sent = Arc<Mutex<Vec<Vec<u8>>>>;
    /// Answers questions from a list and confirms everything else.
    #[derive(Clone, Default)]
    pub struct Fake {
        pub answers: Vec<(Vec<u8>, Vec<(usize, u8)>)>,
        pub sent: Sent,
        pub silent: bool,
    }
    impl Fake {
        /// Adds an answer that starts like the question, with some bytes set.
        pub fn with(mut self, question: &[u8], bytes: &[(usize, u8)]) -> Self {
            self.answers.push((question.to_vec(), bytes.to_vec()));
            self
        }
        /// The packets that changed something, without the ones that save.
        pub fn changes(&self) -> Vec<Vec<u8>> {
            self.sent.lock().unwrap().drain(..).filter(|p| p[1] != 0x12).collect()
        }
    }
    impl Port for Fake {
        fn ask(&self, packet: &[u8], _: usize) -> Option<Vec<u8>> {
            self.sent.lock().unwrap().push(packet.to_vec());
            if self.silent {
                return None;
            }
            let mut answer = packet.to_vec();
            answer.resize(65, 0);
            if packet[1] == 0x12 {
                // Longest match first, so that 12 04 02 is not taken for 12 04.
                let found = self.answers.iter().filter(|(q, _)| packet.starts_with(q)).max_by_key(|(q, _)| q.len())?;
                found.1.iter().for_each(|(i, b)| answer[*i] = *b);
            }
            Some(answer)
        }
        fn tell(&self, packet: &[u8]) -> bool {
            self.sent.lock().unwrap().push(packet.to_vec());
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(path: &str, product: u16, usage_page: u16, output_len: usize) -> hid::Info {
        hid::Info { path: path.into(), name: String::new(), product, usage_page, usage: 1, input_len: 64, output_len, feature_len: 0, reports: vec![] }
    }

    #[test]
    fn tells_answers_from_other_reports() {
        let asked = [0, 0x12, 0x07];
        let mut got = vec![0u8; 65];
        assert_eq!(judge(&asked, &got, 3), Answer::Refused);
        got[1..3].copy_from_slice(&[0x12, 0x01]);
        assert_eq!(judge(&asked, &got, 3), Answer::Other);
        got[2] = 0x07;
        assert_eq!(judge(&asked, &got, 3), Answer::Good);
        got[1..3].copy_from_slice(&[0xFF, 0xAA]);
        assert_eq!(judge(&asked, &got, 3), Answer::Refused);
        assert_eq!(judge(&asked, &[], 3), Answer::Other);
    }

    #[test]
    fn finds_the_interface_that_takes_commands() {
        let devices = [
            info(r"\\?\HID#VID_0B05&PID_1A72&MI_00&Col01#8", 0x1A72, 0x01, 2),
            info(r"\\?\HID#VID_0B05&PID_1A72&MI_00&Col02#8", 0x1A72, 0xFF01, 65),
            info(r"\\?\HID#VID_0B05&PID_1A72&MI_01#8", 0x1A72, 0xFF00, 65),
            info(r"\\?\HID#VID_0B05&PID_1875&MI_01#8", 0x1875, 0x0C, 65),
            info(r"\\?\HID#VID_0B05&PID_1875&MI_02#8", 0x1875, 0xFF00, 65),
        ];
        assert_eq!(interface(&devices, 0x1A72, Some("mi_00"), 65), Some(&devices[1]));
        assert_eq!(interface(&devices, 0x1875, None, 65), Some(&devices[4]));
        assert_eq!(interface(&devices, 0x1A72, Some("mi_05"), 65), None);
    }
}
