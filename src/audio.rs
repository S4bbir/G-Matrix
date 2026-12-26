//! Volume and mute of the default speaker and microphone.
use crate::Result;
use std::{ffi::c_void, ptr};
use windows_sys::{Win32::System::Com::*, core::GUID};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum End {
    Speaker = 0,
    Microphone = 1,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Level {
    pub percent: u8,
    pub muted: bool,
}

const ENUMERATOR_CLASS: GUID = GUID::from_u128(0xbcde0395_e52f_467c_8e3d_c4579291692e);
const ENUMERATOR: GUID = GUID::from_u128(0xa95664d2_9614_4f35_a746_de8db63617e6);
const VOLUME: GUID = GUID::from_u128(0x5cdf2c82_841e_4546_9722_0cf74078229a);

/// A COM object, released when dropped. `call` picks a method by its place in the interface.
pub(crate) struct Com(pub(crate) *mut c_void);
impl Com {
    /// # Safety
    /// `T` must be the type of method number `slot`.
    pub(crate) unsafe fn method<T: Copy>(&self, slot: usize) -> T {
        unsafe {
            let table = *(self.0 as *const *const *const c_void);
            std::mem::transmute_copy(&*table.add(slot))
        }
    }
}
impl Drop for Com {
    fn drop(&mut self) {
        unsafe { self.method::<unsafe extern "system" fn(*mut c_void) -> u32>(2)(self.0) };
    }
}

fn enumerator() -> Option<Com> {
    unsafe {
        // Harmless when COM is already running on this thread.
        CoInitializeEx(ptr::null(), COINIT_MULTITHREADED as u32);
        let mut p = ptr::null_mut();
        if CoCreateInstance(&ENUMERATOR_CLASS, ptr::null_mut(), CLSCTX_ALL, &ENUMERATOR, &mut p) < 0 {
            return None;
        }
        Some(Com(p))
    }
}

pub(crate) fn device(end: End) -> Option<Com> {
    type GetDefault = unsafe extern "system" fn(*mut c_void, i32, i32, *mut *mut c_void) -> i32;
    let enumerator = enumerator()?;
    unsafe {
        let mut p = ptr::null_mut();
        if enumerator.method::<GetDefault>(4)(enumerator.0, end as i32, 0, &mut p) < 0 {
            return None;
        }
        Some(Com(p))
    }
}

pub(crate) fn activate(device: &Com, interface: &GUID) -> Option<Com> {
    type Activate = unsafe extern "system" fn(*mut c_void, *const GUID, u32, *const c_void, *mut *mut c_void) -> i32;
    let mut p = ptr::null_mut();
    let result = unsafe { device.method::<Activate>(3)(device.0, interface, CLSCTX_ALL, ptr::null(), &mut p) };
    (result >= 0).then_some(Com(p))
}

/// Windows' name for this device, to notice when another one becomes the default.
pub(crate) fn device_id(device: &Com) -> Option<String> {
    unsafe {
        let mut p: *mut u16 = ptr::null_mut();
        if device.method::<unsafe extern "system" fn(*mut c_void, *mut *mut u16) -> i32>(5)(device.0, &mut p) < 0 {
            return None;
        }
        let length = (0..).take_while(|i| *p.add(*i) != 0).count();
        let id = String::from_utf16_lossy(std::slice::from_raw_parts(p, length));
        CoTaskMemFree(p as *const c_void);
        Some(id)
    }
}

/// Every speaker and headphone that is connected.
#[cfg(test)]
pub(crate) fn speakers() -> Vec<Com> {
    type List = unsafe extern "system" fn(*mut c_void, i32, u32, *mut *mut c_void) -> i32;
    let Some(all) = enumerator() else { return vec![] };
    unsafe {
        let mut p = ptr::null_mut();
        if all.method::<List>(3)(all.0, 0, 1, &mut p) < 0 {
            return vec![];
        }
        let list = Com(p);
        let mut count = 0u32;
        list.method::<unsafe extern "system" fn(*mut c_void, *mut u32) -> i32>(3)(list.0, &mut count);
        let one = |i| {
            let mut p = ptr::null_mut();
            let ok = list.method::<unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32>(4)(list.0, i, &mut p) >= 0;
            ok.then_some(Com(p))
        };
        (0..count).filter_map(one).collect()
    }
}

/// The device's name as Windows shows it, such as "Speakers (Realtek(R) Audio)".
pub fn name(end: End) -> Option<String> {
    name_of(&device(end)?)
}
pub(crate) fn name_of(device: &Com) -> Option<String> {
    #[repr(C)]
    struct Key(GUID, u32);
    #[repr(C)]
    struct Value {
        kind: u16,
        reserved: [u16; 3],
        text: *mut u16,
        more: usize,
    }
    const NAME: Key = Key(GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), 14);
    const TEXT: u16 = 31;
    unsafe {
        let mut p = ptr::null_mut();
        if device.method::<unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32>(4)(device.0, 0, &mut p) < 0 {
            return None;
        }
        let store = Com(p);
        let mut value = Value { kind: 0, reserved: [0; 3], text: ptr::null_mut(), more: 0 };
        let read = store.method::<unsafe extern "system" fn(*mut c_void, *const Key, *mut Value) -> i32>(5)(store.0, &NAME, &mut value);
        if read < 0 || value.kind != TEXT || value.text.is_null() {
            return None;
        }
        let length = (0..).take_while(|i| *value.text.add(*i) != 0).count();
        let name = String::from_utf16_lossy(std::slice::from_raw_parts(value.text, length));
        CoTaskMemFree(value.text as *const c_void);
        Some(name)
    }
}

/// How loud a device is right now. It only reads what Windows already measures, and records nothing.
pub struct Meter(Com);
impl Meter {
    pub fn open(end: End) -> Option<Self> {
        const METER: GUID = GUID::from_u128(0xc02216f6_8c67_4b5b_9d00_d008e73e0064);
        activate(&device(end)?, &METER).map(Self)
    }
    /// From 0 to 1.
    pub fn peak(&self) -> f32 {
        let mut peak = 0f32;
        unsafe { self.0.method::<unsafe extern "system" fn(*mut c_void, *mut f32) -> i32>(3)(self.0.0, &mut peak) };
        peak.clamp(0.0, 1.0)
    }
}

fn volume(end: End) -> Option<Com> {
    activate(&device(end)?, &VOLUME)
}

pub fn level(end: End) -> Option<Level> {
    let v = volume(end)?;
    let (mut scalar, mut muted) = (0f32, 0i32);
    unsafe {
        v.method::<unsafe extern "system" fn(*mut c_void, *mut f32) -> i32>(9)(v.0, &mut scalar);
        v.method::<unsafe extern "system" fn(*mut c_void, *mut i32) -> i32>(15)(v.0, &mut muted);
    }
    Some(Level { percent: (scalar * 100.0).round() as u8, muted: muted != 0 })
}

pub fn set(end: End, level: Level) -> Result<()> {
    let v = volume(end).ok_or("Windows has no default device for this.")?;
    let ok = unsafe {
        let a = v.method::<unsafe extern "system" fn(*mut c_void, f32, *const GUID) -> i32>(7)(
            v.0,
            level.percent.min(100) as f32 / 100.0,
            ptr::null(),
        );
        let b = v.method::<unsafe extern "system" fn(*mut c_void, i32, *const GUID) -> i32>(14)(v.0, level.muted as i32, ptr::null());
        a >= 0 && b >= 0
    };
    if ok { Ok(()) } else { Err("Windows did not accept the volume change.".into()) }
}
