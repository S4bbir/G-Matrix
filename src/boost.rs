//! Windows' "Loudness Equalization", which raises quiet sound on one speaker or headphone.
use crate::{Result, audio::{self, Com, End}};
use std::{ffi::c_void, mem, ptr};
use windows_sys::{Win32::System::Com::*, core::GUID};

#[repr(C)]
#[derive(Clone, Copy)]
struct Key(GUID, u32);

/// Realtek's driver has its own switch; every other device uses the one of Windows.
const REALTEK: Key = Key(GUID::from_u128(0xe0a941a0_88a2_4df5_8d6b_dd20bb06e8fb), 4);
const WINDOWS: Key = Key(GUID::from_u128(0xfc52a749_4be9_4510_896e_966ba6525980), 3);
const POLICY_CLASS: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);
const POLICY: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
const EMPTY: u16 = 0;
const BOOL: u16 = 11;

#[repr(C)]
#[derive(Clone, Copy)]
struct Value {
    kind: u16,
    reserved: [u16; 3],
    data: [u64; 2],
}

/// The part of Windows that the Sound control panel uses to change effects.
struct Policy(Com);
type Access = unsafe extern "system" fn(*mut c_void, *const u16, i32, *const Key, *mut Value) -> i32;
impl Policy {
    fn open() -> Option<Self> {
        let mut p = ptr::null_mut();
        let ok = unsafe { CoCreateInstance(&POLICY_CLASS, ptr::null_mut(), CLSCTX_ALL, &POLICY, &mut p) } >= 0;
        ok.then_some(Self(Com(p)))
    }
    fn get(&self, id: &[u16], key: &Key) -> Option<Value> {
        let mut value: Value = unsafe { mem::zeroed() };
        let read = unsafe { self.0.method::<Access>(11)(self.0.0, id.as_ptr(), 1, key, &mut value) };
        (read >= 0 && value.kind != EMPTY).then_some(value)
    }
    fn set(&self, id: &[u16], key: &Key, mut value: Value) -> i32 {
        unsafe { self.0.method::<Access>(12)(self.0.0, id.as_ptr(), 1, key, &mut value) }
    }
}

fn is_on(value: &Value) -> bool {
    // A yes/no value fills two bytes, a number four.
    if value.kind == BOOL { value.data[0] as u16 != 0 } else { value.data[0] as u32 != 0 }
}

fn state_of(device: &Com) -> Option<bool> {
    let id: Vec<u16> = audio::device_id(device)?.encode_utf16().chain([0]).collect();
    let policy = Policy::open()?;
    let value = policy.get(&id, &REALTEK).or_else(|| policy.get(&id, &WINDOWS));
    Some(value.is_some_and(|v| is_on(&v)))
}

fn switch(device: &Com, on: bool) -> Result<()> {
    let id: Vec<u16> = audio::device_id(device).ok_or("The speaker is gone.")?.encode_utf16().chain([0]).collect();
    let policy = Policy::open().ok_or("Windows does not offer sound boost on this PC.")?;
    let (key, kind) = match policy.get(&id, &REALTEK) {
        Some(v) => (REALTEK, v.kind),
        None => (WINDOWS, BOOL),
    };
    let data = if kind == BOOL { if on { 0xFFFF } else { 0 } } else { on as u64 };
    let result = policy.set(&id, &key, Value { kind, reserved: [0; 3], data: [data, 0] });
    if result < 0 { Err(format!("Windows did not accept sound boost for this device (error {result:#x}).")) } else { Ok(()) }
}

/// Whether the default speaker's boost is on. `None` when there is no speaker.
pub fn state() -> Option<bool> {
    state_of(&audio::device(End::Speaker)?)
}
pub fn set(on: bool) -> Result<()> {
    switch(&audio::device(End::Speaker).ok_or("Windows has no default speaker.")?, on)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spectrum::Recorder;
    use std::{f32::consts::PI, thread, time::{Duration, Instant}};

    /// Plays a quiet tone and returns how loud it comes out, in dB, before and at the speaker's level meter.
    fn loudness(device: &Com, volume: f32) -> Option<(f32, f32)> {
        const CLIENT: GUID = GUID::from_u128(0x1cb9ad4c_dbfa_4c32_b178_c2f568a703b2);
        const RENDER: GUID = GUID::from_u128(0xf294acfc_3146_4483_a7bf_addca7c260e2);
        const METER: GUID = GUID::from_u128(0xc02216f6_8c67_4b5b_9d00_d008e73e0064);
        type Initialize = unsafe extern "system" fn(*mut c_void, i32, u32, i64, i64, *const u8, *const GUID) -> i32;
        type Get = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;
        let client = audio::activate(device, &CLIENT)?;
        let meter = audio::activate(device, &METER)?;
        unsafe {
            let mut format: *mut u8 = ptr::null_mut();
            client.method::<unsafe extern "system" fn(*mut c_void, *mut *mut u8) -> i32>(8)(client.0, &mut format);
            let channels = (format.add(2) as *const u16).read_unaligned() as usize;
            let rate = (format.add(4) as *const u32).read_unaligned() as f32;
            assert_eq!((format.add(14) as *const u16).read_unaligned(), 32);
            let hr = client.method::<Initialize>(3)(client.0, 0, 0, 2_000_000, 0, format, ptr::null());
            CoTaskMemFree(format as *const c_void);
            if hr < 0 {
                return None;
            }
            let mut p = ptr::null_mut();
            client.method::<unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> i32>(14)(client.0, &RENDER, &mut p);
            let render = Com(p);
            let mut size = 0;
            client.method::<Get>(4)(client.0, &mut size);
            let recorder = Recorder::start(device)?;
            client.method::<unsafe extern "system" fn(*mut c_void) -> i32>(10)(client.0);
            let (start, mut n, mut heard, mut peak) = (Instant::now(), 0u32, vec![], 0f32);
            while start.elapsed() < Duration::from_millis(2600) {
                let mut waiting = 0;
                client.method::<Get>(6)(client.0, &mut waiting);
                let free = size - waiting;
                let mut data: *mut f32 = ptr::null_mut();
                if free > 0 && render.method::<unsafe extern "system" fn(*mut c_void, u32, *mut *mut f32) -> i32>(3)(render.0, free, &mut data) >= 0 {
                    for i in 0..free as usize * channels {
                        *data.add(i) = volume * (2.0 * PI * 1000.0 * ((n as usize + i / channels) as f32 % rate) / rate).sin();
                    }
                    n += free;
                    render.method::<unsafe extern "system" fn(*mut c_void, u32, u32) -> i32>(4)(render.0, free, 0);
                }
                thread::sleep(Duration::from_millis(15));
                recorder.read(&mut heard);
                if start.elapsed() > Duration::from_millis(1600) {
                    let mut now = 0f32;
                    meter.method::<unsafe extern "system" fn(*mut c_void, *mut f32) -> i32>(3)(meter.0, &mut now);
                    peak = peak.max(now);
                }
            }
            client.method::<unsafe extern "system" fn(*mut c_void) -> i32>(11)(client.0);
            // Only the tone counts, so other sound does not disturb the result.
            let last = &heard[heard.len().saturating_sub((recorder.rate * 0.8) as usize)..];
            let turn = |i: usize| 2.0 * PI * (1000.0 * i as f32 % recorder.rate) / recorder.rate;
            let part = |f: fn(f32) -> f32| last.iter().enumerate().map(|(i, s)| s * f(turn(i))).sum::<f32>() * 2.0 / last.len() as f32;
            let tone = part(f32::sin).hypot(part(f32::cos));
            Some((20.0 * tone.max(1e-6).log10(), 20.0 * peak.max(1e-6).log10()))
        }
    }

    /// Waits for a quiet moment, because the meter hears every app.
    fn quiet(device: &Com) -> bool {
        const METER: GUID = GUID::from_u128(0xc02216f6_8c67_4b5b_9d00_d008e73e0064);
        let Some(meter) = audio::activate(device, &METER) else { return false };
        let mut calm = 0;
        for _ in 0..80 {
            let mut now = 0f32;
            unsafe { meter.method::<unsafe extern "system" fn(*mut c_void, *mut f32) -> i32>(3)(meter.0, &mut now) };
            calm = if now < 0.0005 { calm + 1 } else { 0 };
            if calm == 4 {
                return true;
            }
            thread::sleep(Duration::from_millis(100));
        }
        false
    }

    /// Changes the boost of every connected speaker for a moment and puts it back.
    #[test]
    #[ignore = "plays a quiet tone and changes a sound setting"]
    fn boost_makes_quiet_sound_louder() {
        for device in audio::speakers() {
            if std::env::var("ONLY").is_ok_and(|only| !audio::name_of(&device).unwrap_or_default().contains(&only)) {
                continue;
            }
            let before = state_of(&device);
            println!("{:?}: boost {before:?}", audio::name_of(&device));
            for on in [false, true] {
                println!("  set {on}: {:?}, now {:?}", switch(&device, on), state_of(&device));
                thread::sleep(Duration::from_millis(700));
                for db in [-45.0f32, -45.0] {
                    let quiet = quiet(&device);
                    println!("    quiet: {quiet}, a tone of {db} dB comes out at {:?}", loudness(&device, 10f32.powf(db / 20.0)));
                }
            }
            println!("  put back: {:?}, now {:?}", switch(&device, before.unwrap_or(false)), state_of(&device));
        }
    }

    /// For a speaker that is already playing: compares the sound before and after its effects.
    #[test]
    #[ignore = "changes a sound setting for a moment"]
    fn boost_changes_what_is_playing() {
        const METER: GUID = GUID::from_u128(0xc02216f6_8c67_4b5b_9d00_d008e73e0064);
        let device = audio::device(End::Speaker).unwrap();
        let before = state_of(&device);
        println!("{:?}: {before:?}", audio::name_of(&device));
        for on in [false, true, false, true] {
            switch(&device, on).unwrap();
            thread::sleep(Duration::from_millis(600));
            let (meter, recorder) = (audio::activate(&device, &METER).unwrap(), Recorder::start(&device).unwrap());
            let (mut raw, mut out) = (0f32, 0f32);
            for _ in 0..200 {
                let (mut now, mut heard) = (0f32, vec![]);
                unsafe { meter.method::<unsafe extern "system" fn(*mut c_void, *mut f32) -> i32>(3)(meter.0, &mut now) };
                recorder.read(&mut heard);
                raw += heard.iter().fold(0f32, |a, s| a.max(s.abs()));
                out += now;
                thread::sleep(Duration::from_millis(15));
            }
            println!("  boost {on}: before {:.4}, after {:.4}, {:+.1} dB", raw / 200.0, out / 200.0, 20.0 * (out / raw.max(1e-6)).log10());
        }
        println!("put back {:?}", switch(&device, before.unwrap_or(false)));
    }
}
