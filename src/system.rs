//! Windows integration: start-up entry, restart, model name and other control apps.
use crate::Result;
use std::{ffi::c_void, os::windows::process::CommandExt, process::Command, ptr, time::{Duration, Instant}};
use sysinfo::System;
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE, WAIT_OBJECT_0},
    System::{
        Registry::*,
        SystemInformation::GetTickCount64,
        Threading::{CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent, WaitForMultipleObjects},
    },
    UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow},
};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn read_registry(root: HKEY, key: &str, name: &str) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut bytes = std::mem::size_of_val(&buffer) as u32;
    let code = unsafe {
        RegGetValueW(
            root,
            wide(key).as_ptr(),
            wide(name).as_ptr(),
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            buffer.as_mut_ptr() as *mut c_void,
            &mut bytes,
        )
    };
    (code == 0).then(|| String::from_utf16_lossy(&buffer[..(bytes as usize / 2).saturating_sub(1)]))
}

pub fn read_user_registry(key: &str, name: &str) -> Option<String> {
    read_registry(HKEY_CURRENT_USER, key, name)
}

/// "ROG Strix G16 G614PH_G614PH" becomes "ROG Strix G16 G614PH". Some names have a line inside too,
/// as in "VivoBook_ASUSLaptop X515EA_X515EA".
fn model_name(raw: &str) -> String {
    raw.rsplit_once('_').map_or(raw, |(name, _)| name).replace('_', " ").trim().to_owned()
}

pub fn model() -> String {
    read_registry(HKEY_LOCAL_MACHINE, r"HARDWARE\DESCRIPTION\System\BIOS", "SystemProductName")
        .map(|m| model_name(&m))
        .unwrap_or_else(|| "Unknown laptop".into())
}

pub fn cpu_name() -> String {
    read_registry(HKEY_LOCAL_MACHINE, r"HARDWARE\DESCRIPTION\System\CentralProcessor\0", "ProcessorNameString")
        .map(|n| n.trim().to_owned())
        .unwrap_or_default()
}

/// Names of the graphics adapters Windows has a driver for.
pub fn graphics_adapters() -> Vec<String> {
    const CLASS: &str = r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let mut names: Vec<String> =
        (0..16).filter_map(|i| read_registry(HKEY_LOCAL_MACHINE, &format!("{CLASS}\\{i:04}"), "DriverDesc")).collect();
    names.dedup();
    names
}

pub fn cpu_base_mhz() -> Option<u32> {
    let (mut value, mut size) = (0u32, 4u32);
    let code = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            wide(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0").as_ptr(),
            wide("~MHz").as_ptr(),
            RRF_RT_REG_DWORD,
            ptr::null_mut(),
            &mut value as *mut u32 as *mut c_void,
            &mut size,
        )
    };
    (code == 0).then_some(value)
}

pub fn bios() -> String {
    let get = |name| read_registry(HKEY_LOCAL_MACHINE, r"HARDWARE\DESCRIPTION\System\BIOS", name).unwrap_or_default();
    format!("{} ({})", get("BIOSVersion"), get("BIOSReleaseDate"))
}

/// Sets how solid a window is, 255 being fully. A window that lets clicks through
/// stays invisible until this is set, and it may take a moment to exist.
pub fn see_through(title: &str, alpha: u8) {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    let title = wide(title);
    for _ in 0..50 {
        unsafe {
            let window = FindWindowW(std::ptr::null(), title.as_ptr());
            if !window.is_null() {
                SetWindowLongPtrW(window, GWL_EXSTYLE, GetWindowLongPtrW(window, GWL_EXSTYLE) | (WS_EX_LAYERED | WS_EX_TRANSPARENT) as isize);
                if SetLayeredWindowAttributes(window, 0, alpha, LWA_ALPHA) != 0 && IsWindowVisible(window) != 0 {
                    return;
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

pub fn open_link(url: &str) {
    let _ = Command::new("explorer").arg(url).spawn();
}

pub fn starts_with_windows() -> bool {
    read_user_registry(RUN_KEY, "GMatrix").is_some()
}

/// Replaces the start-up entry of versions up to 0.1, which were called G-Matrix.
pub fn adopt_old_start() {
    const OLD: &str = "G-Matrix";
    if read_user_registry(RUN_KEY, OLD).is_some() && set_start_with_windows(true).is_ok() {
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), wide(OLD).as_ptr()) };
    }
}

fn start_command() -> Result<String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(format!("\"{}\" --tray", exe.display()))
}

/// Lets Windows start the file that is in use now, after a new version was put beside the old one or the file was moved.
pub fn follow_this_file() {
    if let (Some(old), Ok(new)) = (read_user_registry(RUN_KEY, "GMatrix"), start_command())
        && old != new
    {
        let _ = set_start_with_windows(true);
    }
}

pub fn set_start_with_windows(on: bool) -> Result<()> {
    let code = unsafe {
        if on {
            let value = wide(&start_command()?);
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                wide(RUN_KEY).as_ptr(),
                wide("GMatrix").as_ptr(),
                REG_SZ,
                value.as_ptr() as *const c_void,
                value.len() as u32 * 2,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(RUN_KEY).as_ptr(), wide("GMatrix").as_ptr())
        }
    };
    if code == 0 { Ok(()) } else { Err(format!("Windows could not change the start-up entry (error {code}).")) }
}

pub fn restart() -> Result<()> {
    Command::new("shutdown")
        .args(["/r", "/t", "5", "/c", "GMatrix is restarting to finish your change."])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("Windows could not restart: {e}"))
}

/// Unix time of the last boot, used to tell whether a restart has happened.
pub fn boot_time() -> u64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    now.saturating_sub(unsafe { GetTickCount64() } / 1000)
}
pub fn same_boot(a: u64, b: u64) -> bool {
    a.abs_diff(b) < 60
}

/// Another running app that controls the same settings.
pub fn rival(system: &System) -> Option<&'static str> {
    const RIVALS: [(&str, &str); 4] = [
        ("ghelper.exe", "G-Helper"),
        ("armourycrate.exe", "Armoury Crate"),
        ("armourycrate.service.exe", "Armoury Crate"),
        ("armourycrate.usersessionhelper.exe", "Armoury Crate"),
    ];
    system.processes().values().find_map(|p| {
        let name = p.name().to_string_lossy().to_ascii_lowercase();
        RIVALS.iter().find(|(exe, _)| *exe == name).map(|(_, label)| *label)
    })
}

/// What a running GMatrix is asked by one that was opened after it.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Call {
    Open,
    Quit,
}
pub struct Calls([HANDLE; 2]);
// Event handles may be used from any thread.
unsafe impl Send for Calls {}

impl Calls {
    /// Waits for the next call.
    pub fn next(&self) -> Option<Call> {
        match unsafe { WaitForMultipleObjects(2, self.0.as_ptr(), 0, INFINITE) } {
            WAIT_OBJECT_0 => Some(Call::Open),
            n if n == WAIT_OBJECT_0 + 1 => Some(Call::Quit),
            _ => None,
        }
    }
}

pub enum Start {
    /// No other GMatrix is running.
    First(Calls),
    /// The running one shows its window.
    Elsewhere,
    /// The running one does not answer, as versions up to 0.2.5.
    NoAnswer,
}

/// Lets only one GMatrix run. The running one is asked to show its window, or to make room if it is another version.
/// With `quiet`, as when Windows starts, the running one is left alone.
pub fn claim_single_instance(quiet: bool) -> Start {
    // The second name is the one of versions up to 0.1.
    claim(&["Local\\GMatrix-app", "Local\\G-Matrix-app"], crate::release::VERSION, quiet)
}

fn claim(names: &[&str], version: &str, quiet: bool) -> Start {
    let (open, quit) = (format!("{}-open-{version}", names[0]), format!("{}-quit", names[0]));
    let (began, mut asked) = (Instant::now(), false);
    loop {
        if hold(names) {
            // These stay open for as long as the app runs, and so does what hold() opened.
            return Start::First(Calls([&open, &quit].map(|name| unsafe { CreateEventW(ptr::null(), 0, 0, wide(name).as_ptr()) })));
        }
        if quiet || (!asked && call(&open)) {
            return Start::Elsewhere;
        }
        asked = asked || call(&quit);
        // Another one that has just been opened needs a moment before it can be called.
        if began.elapsed() > Duration::from_secs(if asked { 15 } else { 1 }) {
            return Start::NoAnswer;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn hold(names: &[&str]) -> bool {
    let mut held = Vec::new();
    for name in names {
        let (handle, there) = unsafe { (CreateMutexW(ptr::null(), 0, wide(name).as_ptr()), GetLastError() == ERROR_ALREADY_EXISTS) };
        if !handle.is_null() {
            held.push(handle);
        }
        if handle.is_null() || there {
            held.iter().for_each(|h| unsafe { _ = CloseHandle(*h) });
            return false;
        }
    }
    true
}

fn call(name: &str) -> bool {
    unsafe {
        let event = OpenEventW(EVENT_MODIFY_STATE, 0, wide(name).as_ptr());
        if event.is_null() {
            return false;
        }
        // Only the program the user has just opened may pass on the right to come to the front.
        AllowSetForegroundWindow(ASFW_ANY);
        let called = SetEvent(event) != 0;
        CloseHandle(event);
        called
    }
}

#[cfg(test)]
mod tests {
    use super::{Call, Start, claim};

    #[test]
    fn a_second_one_calls_the_first() {
        let name = format!("Local\\GMatrix-test-{}", std::process::id());
        let names = [name.as_str()];
        let Start::First(calls) = claim(&names, "1.0.0", false) else { panic!("nothing else runs") };
        assert!(matches!(claim(&names, "1.0.0", true), Start::Elsewhere));
        assert!(matches!(claim(&names, "1.0.0", false), Start::Elsewhere));
        // Only the second call was heard, because Windows starting it is not a wish to see it.
        assert_eq!(calls.next(), Some(Call::Open));

        let other = format!("{name}-old");
        let old = [other.as_str()];
        assert!(super::hold(&old));
        assert!(matches!(claim(&old, "1.0.0", false), Start::NoAnswer), "versions up to 0.2.5 cannot be called");

        // Another version asks this one to quit. It never does here, so only the call is checked.
        assert!(super::call(&format!("{name}-quit")));
        assert_eq!(calls.next(), Some(Call::Quit));
    }

    #[test]
    fn model_names_lose_only_their_repeated_code() {
        for (raw, name) in [
            ("ROG Strix G16 G614PH_G614PH", "ROG Strix G16 G614PH"),
            ("VivoBook_ASUSLaptop X515EA_X515EA", "VivoBook ASUSLaptop X515EA"),
            ("Zenbook UX425", "Zenbook UX425"),
        ] {
            assert_eq!(super::model_name(raw), name);
        }
    }
}
