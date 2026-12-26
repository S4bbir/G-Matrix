//! Keyboard and mouse: macros, the Windows key lock and simulated keys.
use crate::Result;
use serde::{Deserialize, Serialize};
use std::{
    mem, ptr,
    sync::{Mutex, atomic::{AtomicBool, Ordering}},
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{LPARAM, LRESULT, WPARAM},
    System::{LibraryLoader::GetModuleHandleW, Shutdown::LockWorkStation, SystemInformation::GetTickCount},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Input {
    Key(u16),
    /// 0 left, 1 right, 2 middle.
    Mouse(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Step {
    pub wait_ms: u32,
    pub input: Input,
    pub down: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Macro {
    pub name: String,
    pub steps: Vec<Step>,
}

pub const MAX_STEPS: usize = 300;

struct Recording {
    last: Instant,
    steps: Vec<Step>,
}

static RECORDING: Mutex<Option<Recording>> = Mutex::new(None);
static LOCK_WINDOWS_KEY: AtomicBool = AtomicBool::new(false);
static HOOKED: AtomicBool = AtomicBool::new(false);
static PLAYING: AtomicBool = AtomicBool::new(false);

fn note(input: Input, down: bool) {
    let mut recording = RECORDING.lock().unwrap_or_else(|e| e.into_inner());
    let Some(r) = recording.as_mut().filter(|r| r.steps.len() < MAX_STEPS) else { return };
    // Holding a key repeats its press; a macro needs it once.
    let held = r.steps.iter().rev().find(|s| s.input == input).is_some_and(|s| s.down);
    if held == down {
        return;
    }
    let wait_ms = if r.steps.is_empty() { 0 } else { r.last.elapsed().as_millis().min(10_000) as u32 };
    r.last = Instant::now();
    r.steps.push(Step { wait_ms, input, down });
}

unsafe extern "system" fn keyboard_hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == 0 {
        let key = unsafe { &*(l as *const KBDLLHOOKSTRUCT) };
        if key.flags & LLKHF_INJECTED == 0 {
            let vk = key.vkCode as u16;
            if LOCK_WINDOWS_KEY.load(Ordering::Relaxed) && (vk == VK_LWIN || vk == VK_RWIN) {
                return 1;
            }
            note(Input::Key(vk), key.flags & LLKHF_UP == 0);
        }
    }
    unsafe { CallNextHookEx(ptr::null_mut(), code, w, l) }
}

unsafe extern "system" fn mouse_hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == 0 {
        match w as u32 {
            WM_LBUTTONDOWN => note(Input::Mouse(0), true),
            WM_LBUTTONUP => note(Input::Mouse(0), false),
            WM_RBUTTONDOWN => note(Input::Mouse(1), true),
            WM_RBUTTONUP => note(Input::Mouse(1), false),
            WM_MBUTTONDOWN => note(Input::Mouse(2), true),
            WM_MBUTTONUP => note(Input::Mouse(2), false),
            _ => {}
        }
    }
    unsafe { CallNextHookEx(ptr::null_mut(), code, w, l) }
}

fn needed() -> bool {
    LOCK_WINDOWS_KEY.load(Ordering::Relaxed) || RECORDING.lock().unwrap_or_else(|e| e.into_inner()).is_some()
}

/// Hooks exist only while recording or while the Windows key is locked.
fn ensure_hooks() {
    if HOOKED.swap(true, Ordering::SeqCst) {
        return;
    }
    thread::spawn(|| unsafe {
        let module = GetModuleHandleW(ptr::null());
        let keyboard = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_hook), module, 0);
        let mut mouse: HHOOK = ptr::null_mut();
        let timer = SetTimer(ptr::null_mut(), 0, 200, None);
        let mut message: MSG = mem::zeroed();
        while needed() && GetMessageW(&mut message, ptr::null_mut(), 0, 0) > 0 {
            // The mouse is only watched while recording.
            let recording = RECORDING.lock().unwrap_or_else(|e| e.into_inner()).is_some();
            if recording && mouse.is_null() {
                mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), module, 0);
            } else if !recording && !mouse.is_null() {
                UnhookWindowsHookEx(mouse);
                mouse = ptr::null_mut();
            }
            DispatchMessageW(&message);
        }
        KillTimer(ptr::null_mut(), timer);
        UnhookWindowsHookEx(keyboard);
        if !mouse.is_null() {
            UnhookWindowsHookEx(mouse);
        }
        HOOKED.store(false, Ordering::SeqCst);
        if needed() {
            ensure_hooks();
        }
    });
}

pub fn lock_windows_key(on: bool) {
    LOCK_WINDOWS_KEY.store(on, Ordering::Relaxed);
    if on {
        ensure_hooks();
    }
}

pub fn start_recording() {
    *RECORDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(Recording { last: Instant::now(), steps: vec![] });
    ensure_hooks();
}
pub fn recorded() -> Option<Vec<Step>> {
    RECORDING.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|r| r.steps.clone())
}
/// Ends a recording. The click on the Stop button itself is not part of the macro.
pub fn stop_recording() -> Vec<Step> {
    let mut steps = RECORDING.lock().unwrap_or_else(|e| e.into_inner()).take().map(|r| r.steps).unwrap_or_default();
    trim_stop_click(&mut steps);
    steps
}
fn trim_stop_click(steps: &mut Vec<Step>) {
    if steps.last().is_some_and(|s| s.input == Input::Mouse(0) && !s.down) {
        steps.pop();
    }
    if steps.last().is_some_and(|s| s.input == Input::Mouse(0) && s.down) {
        steps.pop();
    }
    // The release of the Record click arrives first; drop releases without a press.
    let mut held: Vec<Input> = vec![];
    steps.retain(|s| {
        if s.down {
            held.push(s.input);
            true
        } else {
            let found = held.iter().position(|h| *h == s.input);
            found.map(|i| held.remove(i)).is_some()
        }
    });
}

fn send(input: Input, down: bool) {
    unsafe {
        let mut event: INPUT = mem::zeroed();
        match input {
            Input::Key(vk) => {
                event.r#type = INPUT_KEYBOARD;
                event.Anonymous.ki.wVk = vk;
                event.Anonymous.ki.wScan = MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) as u16;
                let extended = matches!(vk, 0x21..=0x28 | 0x2D | 0x2E | 0x5B | 0x5C | 0xA3 | 0xA5 | 0xAD..=0xB7);
                event.Anonymous.ki.dwFlags =
                    if down { 0 } else { KEYEVENTF_KEYUP } | if extended { KEYEVENTF_EXTENDEDKEY } else { 0 };
            }
            Input::Mouse(button) => {
                event.r#type = INPUT_MOUSE;
                event.Anonymous.mi.dwFlags = match (button, down) {
                    (0, true) => MOUSEEVENTF_LEFTDOWN,
                    (0, false) => MOUSEEVENTF_LEFTUP,
                    (1, true) => MOUSEEVENTF_RIGHTDOWN,
                    (1, false) => MOUSEEVENTF_RIGHTUP,
                    (_, true) => MOUSEEVENTF_MIDDLEDOWN,
                    (_, false) => MOUSEEVENTF_MIDDLEUP,
                };
            }
        }
        SendInput(1, &event, mem::size_of::<INPUT>() as i32);
    }
}

/// Presses keys together, then releases them in reverse.
pub fn press(keys: &[u16]) {
    keys.iter().for_each(|k| send(Input::Key(*k), true));
    keys.iter().rev().for_each(|k| send(Input::Key(*k), false));
}

pub fn play(steps: Vec<Step>) -> Result<()> {
    if PLAYING.swap(true, Ordering::SeqCst) {
        return Err("A macro is already playing.".into());
    }
    thread::spawn(move || {
        let mut held = vec![];
        for step in steps.into_iter().take(MAX_STEPS) {
            thread::sleep(Duration::from_millis(step.wait_ms.min(10_000) as u64));
            send(step.input, step.down);
            if step.down { held.push(step.input) } else { held.retain(|h| *h != step.input) }
        }
        // Never leave a key stuck down.
        held.into_iter().for_each(|h| send(h, false));
        PLAYING.store(false, Ordering::SeqCst);
    });
    Ok(())
}

pub fn key_name(input: Input) -> String {
    let vk = match input {
        Input::Mouse(b) => return ["Left click", "Right click", "Middle click"][b.min(2) as usize].into(),
        Input::Key(vk) => vk,
    };
    let mut text = [0u16; 64];
    let extended = matches!(vk, 0x21..=0x28 | 0x2D | 0x2E | 0x5B | 0x5C | 0xA3 | 0xA5);
    let n = unsafe {
        let scan = MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) as i32;
        GetKeyNameTextW(scan << 16 | (extended as i32) << 24, text.as_mut_ptr(), 64)
    };
    if n > 0 { String::from_utf16_lossy(&text[..n as usize]) } else { format!("Key {vk}") }
}

/// The key combination precision touchpad drivers use for "touchpad on/off".
pub fn toggle_touchpad() {
    press(&[VK_LCONTROL, VK_LWIN, VK_F24]);
}
pub fn lock_pc() {
    unsafe { LockWorkStation() };
}
pub fn screen_off() {
    unsafe { PostMessageW(HWND_BROADCAST, WM_SYSCOMMAND, SC_MONITORPOWER as usize, 2) };
}
/// Seconds since the last key press or mouse move.
pub fn idle_seconds() -> u32 {
    unsafe {
        let mut last = LASTINPUTINFO { cbSize: mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
        GetLastInputInfo(&mut last);
        GetTickCount().wrapping_sub(last.dwTime) / 1000
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stop_click_is_left_out() {
        let s = |input, down| Step { wait_ms: 1, input, down };
        let mut steps = vec![
            s(Input::Mouse(0), false),
            s(Input::Key(65), true),
            s(Input::Key(65), false),
            s(Input::Mouse(0), true),
        ];
        trim_stop_click(&mut steps);
        assert_eq!(steps, [s(Input::Key(65), true), s(Input::Key(65), false)]);
    }
}
