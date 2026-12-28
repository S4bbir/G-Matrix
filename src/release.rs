//! New versions of GMatrix itself: looks for one on GitHub, and puts it in the place of this file.
//!
//! Nothing about the laptop or the user is sent. GitHub's public page is asked, because its API
//! refuses people who share an internet address with many others.
use crate::{Result, updates::fetch};
use std::{ffi::c_void, fs, path::{Path, PathBuf}, process::Command, ptr, time::Duration};
use windows_sys::Win32::{
    Foundation::CloseHandle,
    Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VS_FIXEDFILEINFO, VerQueryValueW},
    System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const SERVER: &str = "github.com";
const PROJECT: &str = "/S4bbir/GMatrix/releases";

/// "0.2.10" as numbers. Anything else is no version, so nothing strange gets into an address.
fn numbers(version: &str) -> Option<[u16; 3]> {
    let parts: Vec<u16> = version.split('.').map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let all: [u16; 3] = parts.try_into().ok()?;
    (all.map(|n| n.to_string()).join(".") == version).then_some(all)
}

/// The version GitHub sends visitors of the "latest" page to, if it is newer than `ours`.
fn newer(address: &str, ours: &str) -> Result<Option<String>> {
    let version = address.strip_prefix(&format!("https://{SERVER}{PROJECT}/tag/v")).unwrap_or_default();
    let offered = numbers(version).ok_or("GitHub gave an answer that GMatrix does not understand.")?;
    Ok((Some(offered) > numbers(ours)).then(|| version.to_owned()))
}

/// Looks for a version newer than this one.
pub fn check() -> Result<Option<String>> {
    let answer = fetch("GitHub", SERVER, &format!("{PROJECT}/latest"), false)?;
    newer(&answer.moved_to, VERSION)
}

/// What is new in a version, for the browser.
pub fn page(version: &str) -> String {
    format!("https://{SERVER}{PROJECT}/tag/v{version}")
}

fn beside(exe: &Path, ending: &str) -> PathBuf {
    let mut name = exe.as_os_str().to_owned();
    name.push(ending);
    name.into()
}

/// Downloads a version and puts it in the place of this program. The new one waits until this one has closed.
pub fn install(version: &str) -> Result<()> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    replace(&exe, version)?;
    let after = format!("--after={}", std::process::id());
    let start = Command::new(&exe).arg(after).spawn();
    start.map(|_| ()).map_err(|e| format!("The update is in place, but could not start: {e}. Close GMatrix and open it again."))
}

fn replace(exe: &Path, version: &str) -> Result<()> {
    let wanted = numbers(version).ok_or("This is not a version of GMatrix.")?;
    let file = fetch("GitHub", SERVER, &format!("{PROJECT}/download/v{version}/GMatrix-{version}.exe"), true)?.body;
    let (new, old) = (beside(exe, ".new"), beside(exe, ".old"));
    let result = fs::write(&new, file).map_err(|e| format!("GMatrix cannot write to its own folder: {e}")).and_then(|()| {
        if file_version(&new) != Some(wanted) {
            return Err("The downloaded file is damaged. Nothing was changed.".into());
        }
        let _ = fs::remove_file(&old);
        // Windows lets a running program be renamed, but not overwritten.
        fs::rename(exe, &old).map_err(|e| format!("The update could not take the place of this file: {e}"))?;
        fs::rename(&new, exe).map_err(|e| {
            let _ = fs::rename(&old, exe);
            format!("The update could not take the place of this file: {e}")
        })
    });
    let _ = fs::remove_file(&new);
    result
}

/// The version written inside a program.
fn file_version(file: &Path) -> Option<[u16; 3]> {
    let name: Vec<u16> = file.to_str()?.encode_utf16().chain([0]).collect();
    unsafe {
        let size = GetFileVersionInfoSizeW(name.as_ptr(), ptr::null_mut());
        // Words, because the answer is read as numbers.
        let mut data = vec![0u32; size as usize / 4 + 1];
        if size == 0 || GetFileVersionInfoW(name.as_ptr(), 0, size, data.as_mut_ptr().cast()) == 0 {
            return None;
        }
        let (mut found, mut length): (*mut c_void, u32) = (ptr::null_mut(), 0);
        let root = [b'\\' as u16, 0];
        if VerQueryValueW(data.as_ptr().cast(), root.as_ptr(), &mut found, &mut length) == 0 || (length as usize) < size_of::<VS_FIXEDFILEINFO>() {
            return None;
        }
        let info = &*(found as *const VS_FIXEDFILEINFO);
        Some([(info.dwProductVersionMS >> 16) as u16, info.dwProductVersionMS as u16, (info.dwProductVersionLS >> 16) as u16])
    }
}

/// The first thing a new version does: waits for the old one to close, then deletes it.
pub fn take_over(old: u32) {
    unsafe {
        let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, old);
        if !process.is_null() {
            WaitForSingleObject(process, 20_000);
            CloseHandle(process);
        }
    }
    let Ok(exe) = std::env::current_exe() else { return };
    std::thread::spawn(move || clean(&beside(&exe, ".old")));
}
/// The old monitor window may need a moment longer.
fn clean(old: &Path) {
    for _ in 0..20 {
        if !old.exists() || fs::remove_file(old).is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_newer_version_is_offered() {
        let at = |v: &str| page(v);
        assert_eq!(newer(&at("0.2.10"), "0.2.9"), Ok(Some("0.2.10".into())));
        assert_eq!(newer(&at("0.2.4"), "0.2.4"), Ok(None));
        assert_eq!(newer(&at("0.2.4"), "0.3.0"), Ok(None), "never back to an older one");
        for strange in ["", "https://github.com/login", "https://evil.net/S4bbir/GMatrix/releases/tag/v9.0.0", &at("9.0.0/../x"), &at("+9.0.0"), &at("9.0"), &at("9.0.0-beta")] {
            assert!(newer(strange, "0.2.4").is_err(), "{strange}");
        }
    }

    #[test]
    fn the_old_file_is_deleted_after_the_old_program_closed() {
        let mut old = Command::new("ping").args(["-n", "2", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        take_over(old.id());
        assert!(old.try_wait().unwrap().is_some(), "it was waited for");
        let file = std::env::temp_dir().join(format!("gmatrix-{}.old", std::process::id()));
        fs::write(&file, "x").unwrap();
        clean(&file);
        assert!(!file.exists());
    }

    /// Downloads from GitHub for real: `cargo test --lib a_real_version -- --ignored`.
    #[test]
    #[ignore]
    fn a_real_version_takes_the_place_of_a_file() {
        let answer = fetch("GitHub", SERVER, &format!("{PROJECT}/latest"), false).unwrap();
        let version = newer(&answer.moved_to, "0.0.1").unwrap().expect("something is released");
        assert!(check().is_ok());
        let folder = std::env::temp_dir().join(format!("gmatrix-update-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let exe = folder.join("My GMatrix.exe");
        fs::write(&exe, "old").unwrap();
        assert!(replace(&exe, "0.0.1").is_err(), "there is no such version");
        assert_eq!(fs::read(&exe).unwrap(), b"old");
        replace(&exe, &version).unwrap();
        assert_eq!(file_version(&exe), numbers(&version));
        assert_eq!(fs::read(beside(&exe, ".old")).unwrap(), b"old");
        assert!(!beside(&exe, ".new").exists());
        fs::remove_dir_all(&folder).unwrap();
    }
}
