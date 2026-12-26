//! Windows integration: start-up entry, restart, model name and other control apps.
use crate::Result;
use std::{ffi::c_void, os::windows::process::CommandExt, process::Command, ptr};
use sysinfo::System;
use windows_sys::Win32::{
    Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
    System::{Registry::*, SystemInformation::GetTickCount64, Threading::CreateMutexW},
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

pub fn set_start_with_windows(on: bool) -> Result<()> {
    let code = unsafe {
        if on {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let value = wide(&format!("\"{}\" --tray", exe.display()));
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

/// Returns false when GMatrix is already running.
pub fn claim_single_instance() -> bool {
    // The second name is the one of versions up to 0.1.
    ["Local\\GMatrix-app", "Local\\G-Matrix-app"].iter().all(|name| unsafe {
        let handle = CreateMutexW(ptr::null(), 0, wide(name).as_ptr());
        // The handle is kept open on purpose for as long as the app runs.
        !handle.is_null() && GetLastError() != ERROR_ALREADY_EXISTS
    })
}

#[cfg(test)]
mod tests {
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
