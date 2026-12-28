//! Downloads an update of ASUS, makes sure it is the real one, and starts ASUS's own installer.
use crate::{Result, updates::{self, Item}};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    mem,
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt, io::AsRawHandle},
    path::Path,
    ptr,
    sync::atomic::{AtomicBool, Ordering::Relaxed},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_CANCELLED, GetLastError, INVALID_HANDLE_VALUE},
    Security::{Cryptography::*, WinTrust::*},
    Storage::FileSystem::FILE_SHARE_READ,
    System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject},
    UI::{
        Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW},
        WindowsAndMessaging::SW_SHOWNORMAL,
    },
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stage {
    /// Bytes so far, and of how many.
    Downloading(u64, Option<u64>),
    Checking,
    /// ASUS's installer is open.
    Running,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    Finished,
    /// The user closed the installer or did not allow it.
    Cancelled,
}

const STOPPED: &str = "The download was stopped.";

/// Takes as long as the download and ASUS's installer need.
pub fn install(item: &Item, stop: &AtomicBool, tell: &dyn Fn(Stage)) -> Result<Outcome> {
    let (server, path, name) = parts(item).ok_or("GMatrix cannot install this one by itself.")?;
    let folder = std::env::temp_dir().join("GMatrix update");
    // Something may be left from a time when GMatrix was closed in between.
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(&folder).map_err(|e| format!("There is no place for the download: {e}"))?;
    let file = folder.join(name);
    let result = download(&server, &path, &file, stop, tell).and_then(|()| {
        tell(Stage::Checking);
        // While this is open, no other program can change the file.
        let held = OpenOptions::new().read(true).share_mode(FILE_SHARE_READ).open(&file).map_err(|e| format!("The download cannot be read: {e}"))?;
        if !sha256(&held).is_some_and(|sum| sum.eq_ignore_ascii_case(&item.sha256)) {
            return Err("The download is not the file ASUS describes, so it was deleted. Try again later.".into());
        }
        if !signer(&file, &held).is_some_and(|name| name.starts_with("ASUSTeK")) {
            return Err("The download is not signed by ASUS, so it was deleted.".into());
        }
        if stop.load(Relaxed) {
            return Err(STOPPED.into());
        }
        tell(Stage::Running);
        run(&file)
    });
    let _ = fs::remove_dir_all(&folder);
    if stop.load(Relaxed) && result.is_err() { Ok(Outcome::Cancelled) } else { result }
}

/// Server, address and file name of something GMatrix can install.
fn parts(item: &Item) -> Option<(String, String, String)> {
    let (server, path) = item.link.strip_prefix("https://")?.split_once('/')?;
    let name = path.split(['?', '#']).next()?.rsplit('/').next()?;
    let plain = name.len() < 150 && name.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
    let good = server.ends_with(".asus.com") && plain && name.to_ascii_lowercase().ends_with(".exe") && item.sha256.len() == 64;
    good.then(|| (server.into(), format!("/{path}"), name.into()))
}

pub fn can_install(item: &Item) -> bool {
    parts(item).is_some()
}

fn download(server: &str, path: &str, to: &Path, stop: &AtomicBool, tell: &dyn Fn(Stage)) -> Result<()> {
    let mut file = File::create(to).map_err(|e| format!("The download cannot be saved: {e}"))?;
    let mut done = 0;
    updates::get("ASUS's server", server, path, true, &mut |part, length| {
        if stop.load(Relaxed) {
            return Err(STOPPED.into());
        }
        file.write_all(part).map_err(|e| format!("The download cannot be saved: {e}"))?;
        done += part.len() as u64;
        tell(Stage::Downloading(done, length));
        Ok(())
    })?;
    Ok(())
}

fn sha256(mut file: &File) -> Option<String> {
    unsafe {
        let mut hash = ptr::null_mut();
        if BCryptCreateHash(BCRYPT_SHA256_ALG_HANDLE, &mut hash, ptr::null_mut(), 0, ptr::null(), 0, 0) != 0 {
            return None;
        }
        let mut part = vec![0u8; 1 << 20];
        let mut good = true;
        while good {
            match file.read(&mut part) {
                Ok(0) => break,
                Ok(n) => good = BCryptHashData(hash, part.as_ptr(), n as u32, 0) == 0,
                Err(_) => good = false,
            }
        }
        let mut sum = [0u8; 32];
        good &= BCryptFinishHash(hash, sum.as_mut_ptr(), 32, 0) == 0;
        BCryptDestroyHash(hash);
        good.then(|| sum.iter().map(|b| format!("{b:02x}")).collect())
    }
}

/// Who signed a program, if Windows trusts the signature.
fn signer(path: &Path, held: &File) -> Option<String> {
    let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        let mut file: WINTRUST_FILE_INFO = mem::zeroed();
        file.cbStruct = mem::size_of_val(&file) as u32;
        file.pcwszFilePath = path.as_ptr();
        file.hFile = held.as_raw_handle();
        let mut data: WINTRUST_DATA = mem::zeroed();
        data.cbStruct = mem::size_of_val(&data) as u32;
        data.dwUIChoice = WTD_UI_NONE;
        data.fdwRevocationChecks = WTD_REVOKE_NONE;
        data.dwUnionChoice = WTD_CHOICE_FILE;
        data.Anonymous.pFile = &mut file;
        data.dwStateAction = WTD_STATEACTION_VERIFY;
        let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
        let trusted = WinVerifyTrust(INVALID_HANDLE_VALUE as _, &mut action, (&raw mut data).cast()) == 0;
        let name = trusted.then(|| first_signer(&data)).flatten();
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(INVALID_HANDLE_VALUE as _, &mut action, (&raw mut data).cast());
        name
    }
}
unsafe fn first_signer(data: &WINTRUST_DATA) -> Option<String> {
    unsafe {
        let signer = WTHelperGetProvSignerFromChain(WTHelperProvDataFromStateData(data.hWVTStateData), 0, 0, 0).as_ref()?;
        let certificate = WTHelperGetProvCertFromChain(ptr::from_ref(signer).cast_mut(), 0).as_ref()?.pCert;
        let mut name = [0u16; 256];
        let length = CertGetNameStringW(certificate, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, ptr::null(), name.as_mut_ptr(), name.len() as u32);
        Some(String::from_utf16_lossy(&name[..(length as usize).saturating_sub(1)]))
    }
}

fn run(file: &Path) -> Result<Outcome> {
    let file: Vec<u16> = file.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        let mut info: SHELLEXECUTEINFOW = mem::zeroed();
        info.cbSize = mem::size_of_val(&info) as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS;
        info.lpFile = file.as_ptr();
        info.nShow = SW_SHOWNORMAL;
        if ShellExecuteExW(&mut info) == 0 {
            return match GetLastError() {
                ERROR_CANCELLED => Ok(Outcome::Cancelled),
                e => Err(format!("ASUS's installer could not start (error {e}).")),
            };
        }
        let mut code = 0;
        WaitForSingleObject(info.hProcess, INFINITE);
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
        // ASUS packs its updates with Inno Setup, which ends with 2 or 5 when the user cancels.
        Ok(if matches!(code, 2 | 5) { Outcome::Cancelled } else { Outcome::Finished })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::updates::Status;

    fn item(link: &str) -> Item {
        let mut item = Item::sample("Audio", "2.0", None, Status::New);
        (item.link, item.sha256) = (link.into(), "A".repeat(64));
        item
    }

    #[test]
    fn only_programs_from_asus_are_installed() {
        let (server, path, name) = parts(&item("https://dlcdnets.asus.com/pub/a/Audio_V1.2.exe?model=G614PH")).unwrap();
        assert_eq!((server.as_str(), path.as_str(), name.as_str()), ("dlcdnets.asus.com", "/pub/a/Audio_V1.2.exe?model=G614PH", "Audio_V1.2.exe"));
        for bad in [
            "http://dlcdnets.asus.com/a.exe", "https://evil.net/a.exe", "https://asus.com.evil.net/a.exe", "https://dlcdnets.asus.com/a.zip",
            "https://dlcdnets.asus.com/a%5Cb.exe", "https://www.microsoft.com/store/apps/a.exe", "",
        ] {
            assert!(!can_install(&item(bad)), "{bad}");
        }
        let mut unknown = item("https://dlcdnets.asus.com/a.exe");
        unknown.sha256.clear();
        assert!(!can_install(&unknown), "without a checksum nothing can be compared");
    }

    #[test]
    fn checksums_and_missing_signatures_are_seen() {
        let path = std::env::temp_dir().join(format!("gmatrix-sum-{}.exe", std::process::id()));
        fs::write(&path, "abc").unwrap();
        let file = File::open(&path).unwrap();
        assert_eq!(sha256(&file).unwrap(), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(signer(&path, &file), None);
        drop(file);
        fs::remove_file(&path).unwrap();
    }

    /// Downloads ASUS's smallest package and checks it, without starting it:
    /// `cargo test --lib a_real_package -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn a_real_package_passes_the_checks() {
        let updates = updates::check().unwrap();
        let size = |i: &Item| i.size.split_once(" MB").and_then(|(n, _)| n.parse::<f32>().ok());
        let all = updates.drivers.iter().chain(&updates.bios).filter(|i| can_install(i) && size(i).is_some());
        let item = all.min_by(|a, b| size(a).unwrap().total_cmp(&size(b).unwrap())).unwrap();
        let (server, path, _) = parts(item).unwrap();
        let to = std::env::temp_dir().join(format!("gmatrix-real-{}.exe", std::process::id()));
        let last = std::cell::Cell::new(None);
        download(&server, &path, &to, &AtomicBool::new(false), &|s| last.set(Some(s))).unwrap();
        let file = File::open(&to).unwrap();
        println!("{} {}: {:?}, {:?}", item.title, item.size, last.get(), signer(&to, &file));
        assert!(sha256(&file).unwrap().eq_ignore_ascii_case(&item.sha256));
        assert!(signer(&to, &file).unwrap().starts_with("ASUSTeK"));
        assert!(matches!(last.get(), Some(Stage::Downloading(n, Some(all))) if n == all));
        assert!(download(&server, &path, &to.with_extension("no"), &AtomicBool::new(true), &|_| {}).is_err(), "it can be stopped");
        drop(file);
        fs::remove_file(&to).unwrap();
        let _ = fs::remove_file(to.with_extension("no"));
    }
}
