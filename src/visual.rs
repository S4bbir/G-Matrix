//! Screen color presets and brightness.
use crate::Result;
use serde::{Deserialize, Serialize};
use std::{ffi::c_void, ptr, sync::atomic::{AtomicBool, Ordering}};
use windows_sys::Win32::{
    Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING},
    System::IO::DeviceIoControl,
    UI::Magnification::{MAGCOLOREFFECT, MagInitialize, MagSetFullscreenColorEffect},
};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Visual {
    #[default]
    Default,
    Racing,
    Scenery,
    Strategy,
    Shooter,
    Cinema,
    Eyecare,
    Vivid,
    Reading,
}

impl Visual {
    pub const ALL: [Visual; 9] = [
        Visual::Default,
        Visual::Racing,
        Visual::Scenery,
        Visual::Strategy,
        Visual::Shooter,
        Visual::Cinema,
        Visual::Eyecare,
        Visual::Vivid,
        Visual::Reading,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Visual::Default => "Default",
            Visual::Racing => "Racing",
            Visual::Scenery => "Scenery",
            Visual::Strategy => "RTS/RPG",
            Visual::Shooter => "FPS",
            Visual::Cinema => "Cinema",
            Visual::Eyecare => "Eyecare",
            Visual::Vivid => "Vivid",
            Visual::Reading => "E-Reading",
        }
    }
    pub fn about(self) -> &'static str {
        match self {
            Visual::Default => "The screen's own colors, unchanged.",
            Visual::Racing => "A little more contrast for fast games.",
            Visual::Scenery => "Richer color and contrast for landscapes.",
            Visual::Strategy => "Clearer detail and stronger color.",
            Visual::Shooter => "Lifts dark areas so opponents are easier to see.",
            Visual::Cinema => "Deeper contrast with slightly warm color.",
            Visual::Eyecare => "Warmer color with less blue light.",
            Visual::Vivid => "Strong, saturated color.",
            Visual::Reading => "Black and white, softened for reading.",
        }
    }
    /// Saturation, contrast, brightness shift, and red, green, blue strength.
    fn recipe(self) -> (f32, f32, f32, [f32; 3]) {
        match self {
            Visual::Default => (1.0, 1.0, 0.0, [1.0; 3]),
            Visual::Racing => (1.1, 1.08, 0.0, [1.0; 3]),
            Visual::Scenery => (1.2, 1.06, 0.0, [1.0; 3]),
            Visual::Strategy => (1.15, 1.1, 0.01, [1.0; 3]),
            Visual::Shooter => (1.05, 0.92, 0.08, [1.0; 3]),
            Visual::Cinema => (1.08, 1.12, -0.01, [1.0, 0.98, 0.94]),
            Visual::Eyecare => (0.95, 0.97, 0.0, [1.0, 0.92, 0.75]),
            Visual::Vivid => (1.35, 1.05, 0.0, [1.0; 3]),
            Visual::Reading => (0.0, 0.9, 0.0, [1.0, 0.97, 0.9]),
        }
    }
    /// Row = source channel, column = result channel, last row = constant.
    fn matrix(self) -> [f32; 25] {
        let (saturation, contrast, shift, gain) = self.recipe();
        const LIGHT: [f32; 3] = [0.2126, 0.7152, 0.0722];
        let mut m = [0.0; 25];
        for out in 0..3 {
            for source in 0..3 {
                let same = if source == out { saturation } else { 0.0 };
                m[source * 5 + out] = ((1.0 - saturation) * LIGHT[source] + same) * contrast * gain[out];
            }
            m[20 + out] = (0.5 - 0.5 * contrast + shift) * gain[out];
        }
        m[18] = 1.0;
        m[24] = 1.0;
        m
    }
}

/// Colors the whole screen. Windows removes the effect when G-Matrix closes.
pub fn apply(visual: Visual) -> Result<()> {
    static STARTED: AtomicBool = AtomicBool::new(false);
    if visual == Visual::Default && !STARTED.load(Ordering::Relaxed) {
        return Ok(());
    }
    unsafe {
        if !STARTED.swap(true, Ordering::Relaxed) && MagInitialize() == 0 {
            STARTED.store(false, Ordering::Relaxed);
            return Err("Windows could not start its color filter.".into());
        }
        let effect = MAGCOLOREFFECT { transform: visual.matrix() };
        if MagSetFullscreenColorEffect(&effect) == 0 {
            return Err("Windows refused the color change.".into());
        }
    }
    Ok(())
}

const QUERY: u32 = 0x0023_0498;
const SET: u32 = 0x0023_049C;

fn backlight(code: u32, data: &mut [u8; 3], input: bool) -> bool {
    let path: Vec<u16> = r"\\.\LCD".encode_utf16().chain([0]).collect();
    unsafe {
        let handle = CreateFileW(path.as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, ptr::null(), OPEN_EXISTING, 0, ptr::null_mut());
        if handle == INVALID_HANDLE_VALUE {
            return false;
        }
        let p = data.as_mut_ptr() as *mut c_void;
        let mut n = 0;
        let ok = if input {
            DeviceIoControl(handle, code, p, 3, ptr::null_mut(), 0, &mut n, ptr::null_mut())
        } else {
            DeviceIoControl(handle, code, ptr::null(), 0, p, 3, &mut n, ptr::null_mut())
        };
        CloseHandle(handle);
        ok != 0
    }
}

pub fn brightness() -> Option<u8> {
    let mut data = [0; 3];
    // Policy 1 means the battery value is in use.
    backlight(QUERY, &mut data, false).then(|| if data[0] == 1 && data[2] > 0 { data[2] } else { data[1] })
}

pub fn set_brightness(percent: u8) -> Result<()> {
    let percent = percent.clamp(5, 100);
    if backlight(SET, &mut [3, percent, percent], true) { Ok(()) } else { Err("The screen did not accept the new brightness.".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_changes_nothing_and_reading_is_gray() {
        let m = Visual::Default.matrix();
        for i in 0..25 {
            assert!((m[i] - if i % 6 == 0 { 1.0 } else { 0.0 }).abs() < 1e-6);
        }
        let m = Visual::Reading.matrix();
        assert!((m[0] - 0.2126 * 0.9).abs() < 1e-6 && (m[5] - 0.7152 * 0.9).abs() < 1e-6);
    }
}
