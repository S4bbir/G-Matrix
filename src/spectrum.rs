//! Listens to what the default speaker plays and splits it into four bands, from bass to treble.
use crate::audio::{self, Com, End};
use std::{f32::consts::PI, ffi::c_void, ptr, time::{Duration, Instant}};
use windows_sys::{Win32::System::Com::CoTaskMemFree, core::GUID};

const CLIENT: GUID = GUID::from_u128(0x1cb9ad4c_dbfa_4c32_b178_c2f568a703b2);
const CAPTURE: GUID = GUID::from_u128(0xc8adbd64_e71e_48a0_a4de_185c395cd317);
const LOOPBACK: u32 = 0x0002_0000;
const SILENT: u32 = 2;
const SIZE: usize = 1024;
/// Band limits in Hz.
const EDGES: [f32; 5] = [40.0, 160.0, 600.0, 2500.0, 12000.0];

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Float,
    Int16,
    Int32,
}

pub(crate) struct Recorder {
    client: Com,
    capture: Com,
    id: String,
    kind: Kind,
    channels: usize,
    pub(crate) rate: f32,
}

impl Recorder {
    pub(crate) fn start(device: &Com) -> Option<Self> {
        type Initialize = unsafe extern "system" fn(*mut c_void, i32, u32, i64, i64, *const u8, *const GUID) -> i32;
        type GetService = unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32;
        let id = audio::device_id(device)?;
        let client = audio::activate(device, &CLIENT)?;
        unsafe {
            let mut format: *mut u8 = ptr::null_mut();
            if client.method::<unsafe extern "system" fn(*mut c_void, *mut *mut u8) -> i32>(8)(client.0, &mut format) < 0 {
                return None;
            }
            let word = |at: usize| (format.add(at) as *const u16).read_unaligned();
            let (tag, channels, bits) = (word(0), word(2) as usize, word(14));
            let rate = (format.add(4) as *const u32).read_unaligned() as f32;
            // An extensible format keeps its real type in the first bytes of a GUID.
            let tag = if tag == 0xFFFE { word(24) } else { tag };
            let started = client.method::<Initialize>(3)(client.0, 0, LOOPBACK, 2_000_000, 0, format, ptr::null()) >= 0;
            CoTaskMemFree(format as *const c_void);
            let kind = match (tag, bits) {
                (3, 32) => Kind::Float,
                (1, 16) => Kind::Int16,
                (1, 32) => Kind::Int32,
                _ => return None,
            };
            let mut p = ptr::null_mut();
            if !started || client.method::<GetService>(14)(client.0, &CAPTURE, &mut p) < 0 {
                return None;
            }
            let capture = Com(p);
            if client.method::<unsafe extern "system" fn(*mut c_void) -> i32>(10)(client.0) < 0 {
                return None;
            }
            Some(Self { client, capture, id, kind, channels: channels.max(1), rate })
        }
    }

    /// Adds what was played since the last call. `None` means the speaker is gone.
    pub(crate) fn read(&self, out: &mut Vec<f32>) -> Option<()> {
        type GetBuffer = unsafe extern "system" fn(*mut c_void, *mut *mut u8, *mut u32, *mut u32, *mut u64, *mut u64) -> i32;
        loop {
            let (mut data, mut frames, mut flags) = (ptr::null_mut(), 0u32, 0u32);
            unsafe {
                let got = self.capture.method::<GetBuffer>(3)(self.capture.0, &mut data, &mut frames, &mut flags, ptr::null_mut(), ptr::null_mut());
                if got < 0 {
                    return None;
                }
                if frames == 0 {
                    return Some(());
                }
                for f in 0..frames as usize {
                    let one = |c: usize| {
                        let at = f * self.channels + c;
                        match self.kind {
                            Kind::Float => (data as *const f32).add(at).read_unaligned(),
                            Kind::Int16 => (data as *const i16).add(at).read_unaligned() as f32 / 32768.0,
                            Kind::Int32 => (data as *const i32).add(at).read_unaligned() as f32 / 2147483648.0,
                        }
                    };
                    let sum: f32 = if flags & SILENT != 0 { 0.0 } else { (0..self.channels).map(one).sum() };
                    out.push(sum / self.channels as f32);
                }
                self.capture.method::<unsafe extern "system" fn(*mut c_void, u32) -> i32>(4)(self.capture.0, frames);
            }
        }
    }
}
impl Drop for Recorder {
    fn drop(&mut self) {
        unsafe { self.client.method::<unsafe extern "system" fn(*mut c_void) -> i32>(11)(self.client.0) };
    }
}

fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut half = 1;
    while half < n {
        for k in 0..half {
            let (s, c) = (-PI * k as f32 / half as f32).sin_cos();
            for a in (k..n).step_by(half * 2) {
                let b = a + half;
                let (tr, ti) = (re[b] * c - im[b] * s, re[b] * s + im[b] * c);
                (re[b], im[b]) = (re[a] - tr, im[a] - ti);
                (re[a], im[a]) = (re[a] + tr, im[a] + ti);
            }
        }
        half *= 2;
    }
}

/// The loudest tone in each band, where 1 is as loud as a speaker can play.
fn bands(samples: &[f32], rate: f32) -> [f32; 4] {
    let mut re: Vec<f32> = (0..SIZE)
        .map(|i| samples[i] * (0.5 - 0.5 * (2.0 * PI * i as f32 / SIZE as f32).cos()))
        .collect();
    let mut im = vec![0.0; SIZE];
    fft(&mut re, &mut im);
    std::array::from_fn(|b| {
        let bin = |hz: f32| ((hz * SIZE as f32 / rate).round() as usize).clamp(1, SIZE / 2 - 1);
        let (low, high) = (bin(EDGES[b]), bin(EDGES[b + 1]));
        (low..=high.max(low)).map(|i| re[i].hypot(im[i]) * 4.0 / SIZE as f32).fold(0.0, f32::max)
    })
}

/// Turns loudness into light: follows the volume, jumps up at once and fades out.
#[derive(Default)]
struct Meter {
    peak: [f32; 4],
    level: [f32; 4],
}
impl Meter {
    /// Sound quieter than this is treated as silence.
    const FLOOR: f32 = 0.004;
    fn update(&mut self, now: [f32; 4]) -> [f32; 4] {
        for i in 0..4 {
            self.peak[i] = now[i].max(self.peak[i] * 0.997).max(Self::FLOOR * 2.0);
            let target = if now[i] < Self::FLOOR { 0.0 } else { (now[i] / self.peak[i]).powf(1.4) };
            self.level[i] = target.max(self.level[i] * 0.82 - 0.004).clamp(0.0, 1.0);
        }
        self.level
    }
}

#[derive(Default)]
pub struct Listener {
    recorder: Option<Recorder>,
    samples: Vec<f32>,
    meter: Meter,
    checked: Option<Instant>,
}
impl Listener {
    /// How bright bass to treble should be now, from 0 to 1. Meant to be called about 30 times a second.
    pub fn levels(&mut self) -> [f32; 4] {
        if self.checked.is_none_or(|t| t.elapsed() > Duration::from_secs(2)) {
            self.checked = Some(Instant::now());
            // Follow the user to headphones or another speaker.
            let now = audio::device(End::Speaker).and_then(|d| audio::device_id(&d));
            if self.recorder.as_ref().map(|r| &r.id) != now.as_ref() {
                self.recorder = None;
            }
            if self.recorder.is_none() {
                self.recorder = audio::device(End::Speaker).and_then(|d| Recorder::start(&d));
            }
        }
        let before = self.samples.len();
        if self.recorder.as_ref().is_some_and(|r| r.read(&mut self.samples).is_none()) {
            self.recorder = None;
        }
        let now = match &self.recorder {
            Some(r) if self.samples.len() > before => {
                let extra = self.samples.len().saturating_sub(SIZE);
                self.samples.drain(..extra);
                if self.samples.len() == SIZE { bands(&self.samples, r.rate) } else { [0.0; 4] }
            }
            _ => [0.0; 4],
        };
        self.meter.update(now)
    }
    pub fn is_listening(&self) -> bool {
        self.recorder.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_lights_only_its_band() {
        for (hz, band) in [(90.0, 0), (300.0, 1), (1200.0, 2), (6000.0, 3)] {
            let tone: Vec<f32> = (0..SIZE).map(|i| 0.5 * (2.0 * PI * hz * i as f32 / 48000.0).sin()).collect();
            let b = bands(&tone, 48000.0);
            assert!((b[band] - 0.5).abs() < 0.12, "{hz} Hz: {b:?}");
            assert!((0..4).all(|i| i == band || b[i] < 0.3), "{hz} Hz: {b:?}");
        }
    }

    #[test]
    fn silence_is_dark_and_beats_fade() {
        let mut m = Meter::default();
        assert_eq!(m.update([0.001; 4]), [0.0; 4]);
        assert_eq!(m.update([0.5, 0.0, 0.0, 0.0]), [1.0, 0.0, 0.0, 0.0]);
        let next = m.update([0.0; 4])[0];
        assert!(next > 0.5 && next < 1.0);
        (0..40).for_each(|_| _ = m.update([0.0; 4]));
        assert_eq!(m.level[0], 0.0);
    }
}
