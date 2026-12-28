//! What ASUS offers for this laptop model, compared with what is installed.
//!
//! Only the short model name is sent. `install` gets an update when the user asks for it.
use crate::{Result, system};
use serde_json::Value;
use std::{collections::{HashMap, HashSet}, fs, mem, path::Path, ptr};
use windows_sys::Win32::{
    Devices::{DeviceAndDriverInstallation::*, Properties::*},
    Foundation::DEVPROPKEY,
    Networking::WinHttp::*,
    System::Registry::*,
};

const SERVER: &str = "rog.asus.com";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    New,
    Updated,
    /// The installed version cannot be told.
    Unknown,
    /// Made for a part that this laptop does not have.
    NotHere,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub category: String,
    pub title: String,
    pub version: String,
    pub date: String,
    pub link: String,
    pub installed: Option<String>,
    pub status: Status,
    /// As ASUS writes it, like "14.12 MB".
    pub size: String,
    pub sha256: String,
    /// Windows has to restart afterwards.
    pub restart: bool,
    /// The BIOS or the program inside a part.
    pub firmware: bool,
    /// The devices it is for, cut to what all revisions share.
    hardware: HashSet<String>,
}
impl Item {
    /// For the window's tests.
    #[doc(hidden)]
    pub fn sample(title: &str, version: &str, installed: Option<&str>, status: Status) -> Self {
        let (category, date) = ("Sample".into(), "2026/01/02".into());
        let installed = installed.map(str::to_owned);
        Self { category, title: title.into(), version: version.into(), date, link: String::new(), installed, status, size: "5 MB".into(), sha256: String::new(), restart: true, firmware: title.contains("BIOS"), hardware: HashSet::new() }
    }
    /// Apps in Microsoft's store have no version.
    pub fn in_store(&self) -> bool {
        self.version.to_lowercase().contains("store")
    }
    /// Whether this laptop already has a later version, as after an update from the maker of the part.
    pub fn is_older(&self) -> bool {
        matches!((numbers(&self.version), self.installed.as_deref().and_then(numbers)), (Some(offered), Some(here)) if offered < here)
    }
    /// Opens the page of the app in Windows' own store.
    pub fn store_page(&self) -> Option<String> {
        let id = self.link.split_once("/apps/")?.1.split(['?', '/', '#']).next()?;
        let plain = id.len() == 12 && id.chars().all(|c| c.is_ascii_alphanumeric());
        plain.then(|| format!("ms-windows-store://pdp/?ProductId={id}"))
    }
}

#[derive(Clone, Debug, Default)]
pub struct Updates {
    pub bios: Vec<Item>,
    pub drivers: Vec<Item>,
}
impl Updates {
    pub fn count(&self) -> usize {
        self.bios.iter().chain(&self.drivers).filter(|i| i.status == Status::New).count()
    }
}

/// ASUS's own control apps, which GMatrix stands in for, and decoration.
fn skipped(title: &str) -> bool {
    let names = ["MyASUS", "ASUS Smart Display Control", "Aura Wallpaper", "Virtual Pet", "Virtual Pets", "Virtual Assistant"];
    title.contains("Armoury Crate") || names.contains(&title)
}

fn numbers(version: &str) -> Option<Vec<u32>> {
    let mut all = version.split('.').map(|p| p.trim().parse().ok()).collect::<Option<Vec<u32>>>()?;
    while all.len() > 1 && all.last() == Some(&0) {
        all.pop();
    }
    Some(all)
}
fn major(version: &str) -> Option<u32> {
    numbers(version).map(|n| n[0])
}
fn newest<'a>(versions: impl Iterator<Item = &'a str>) -> Option<String> {
    versions.filter_map(|v| Some((numbers(v)?, v))).max_by(|a, b| a.0.cmp(&b.0)).map(|(_, v)| v.to_owned())
}
fn compare(offered: &str, installed: Option<&str>) -> Status {
    match (numbers(offered), installed.and_then(numbers)) {
        (Some(offered), Some(installed)) if offered > installed => Status::New,
        (Some(_), Some(_)) => Status::Updated,
        _ => Status::Unknown,
    }
}

fn without_revision(id: &str) -> String {
    let id = id.to_uppercase();
    id.find("&REV_").map_or(id.clone(), |at| id[..at].to_owned())
}

/// Something installed: a driver of a device, or an add-on to one.
#[derive(Clone, Debug, Default)]
struct Driver {
    hardware: Vec<String>,
    version: String,
    name: String,
    extension: bool,
}

/// What this laptop has.
#[derive(Default)]
struct Local {
    /// The number after the dot in "G614PH.316".
    bios: String,
    /// Every device that is or was here, also one without a driver or turned off.
    hardware: HashSet<String>,
    drivers: Vec<Driver>,
    /// Versions of ASUS's own packages by name.
    packages: Vec<(String, String)>,
    store: Vec<String>,
    /// Name and version of the parts with their own firmware.
    firmware: Vec<(String, String)>,
    controller: Option<String>,
}

fn read_items(answer: &Value, local: &Local) -> Vec<Item> {
    let text = |v: &Value| v.as_str().unwrap_or_default().trim().to_owned();
    let mut items: Vec<Item> = vec![];
    for group in answer["Result"]["Obj"].as_array().into_iter().flatten() {
        // The versions of one title come newest first.
        let mut titles: Vec<(String, Vec<Item>)> = vec![];
        for file in group["Files"].as_array().into_iter().flatten() {
            let link = text(&file["DownloadUrl"]["Global"]);
            let title = text(&file["Title"]);
            if title.is_empty() || skipped(&title) || !trusted(&link) {
                continue;
            }
            let hardware = file["HardwareInfoList"].as_array().into_iter().flatten();
            let item = Item {
                category: text(&group["Name"]),
                version: text(&file["Version"]).trim_start_matches(['V', 'v']).to_owned(),
                date: text(&file["ReleaseDate"]),
                link,
                installed: None,
                status: Status::Unknown,
                size: text(&file["FileSize"]),
                sha256: text(&file["sha256"]),
                restart: !matches!(file["Reboot"].as_str().map(str::to_owned).unwrap_or_else(|| file["Reboot"].to_string()).as_str(), "0" | "null" | "" | "false"),
                firmware: false,
                hardware: hardware.filter_map(|h| h["hardwareid"].as_str()).map(without_revision).collect(),
                title: title.clone(),
            };
            match titles.iter_mut().find(|(t, _)| *t == title) {
                Some((_, versions)) => versions.push(item),
                None => titles.push((title, vec![item])),
            }
        }
        for (title, versions) in titles {
            // The same title can stand for chips of different makes. The newest that fits this laptop counts.
            let fits: Vec<&Item> = versions.iter().filter(|i| i.hardware.is_empty() || !i.hardware.is_disjoint(&local.hardware)).collect();
            let mut chosen = fits.first().copied().unwrap_or(&versions[0]);
            if title.contains("LAN") {
                // Network chips get separate lines of versions, which do not replace each other.
                let same = |i: &&&Item| local.installed(i).is_some_and(|v| major(&v) == major(&i.version));
                chosen = fits.iter().find(same).copied().unwrap_or(chosen);
            }
            let mut item = chosen.clone();
            if fits.is_empty() {
                item.status = Status::NotHere;
            }
            items.push(item);
        }
    }
    items
}

/// Links are opened in the browser, so only the two places ASUS uses are taken.
fn trusted(link: &str) -> bool {
    let host = link.strip_prefix("https://").and_then(|l| l.split(['/', '?', '#']).next()).unwrap_or_default();
    host.ends_with(".asus.com") || host.ends_with(".microsoft.com")
}

impl Local {
    fn installed(&self, item: &Item) -> Option<String> {
        let wanted = major(&item.version);
        if item.hardware.is_empty() {
            let word = first_word(&item.title)?;
            return newest(self.packages.iter().filter(|(n, v)| n.to_lowercase().contains(&word) && major(v) == wanted).map(|(_, v)| v.as_str()));
        }
        let ours: Vec<&Driver> = self.drivers.iter().filter(|d| d.hardware.iter().any(|h| item.hardware.contains(h))).collect();
        let of = |keep: &dyn Fn(&Driver) -> bool| newest(ours.iter().filter(|d| keep(d)).map(|d| d.version.as_str()));
        // One device can have several drivers. The one numbered like ASUS's is the one it offers.
        of(&|d| major(&d.version) == wanted).or_else(|| of(&|d| !d.extension)).or_else(|| of(&|_| true))
    }

    fn check_driver(&self, item: &mut Item, staged: impl FnOnce(&[&str]) -> Vec<String>) {
        if item.status == Status::NotHere {
            return;
        }
        if item.in_store() {
            let here = first_word(&item.title).is_some_and(|w| self.store.iter().any(|p| p.to_lowercase().contains(&w)));
            item.status = if here { Status::Updated } else { Status::Unknown };
            item.installed = here.then(|| "Installed".into());
            return;
        }
        item.installed = self.installed(item);
        let same = |v: &String| major(v) == major(&item.version);
        if !item.installed.as_ref().is_some_and(same) && !item.hardware.is_empty() {
            // Windows may keep the driver without using it, as for a device that is turned off.
            let ours: Vec<&str> = item.hardware.intersection(&self.hardware).map(String::as_str).collect();
            let kept = newest(staged(&ours).iter().filter(|v| same(v)).map(String::as_str));
            item.installed = kept.or(item.installed.take());
        }
        item.status = compare(&item.version, item.installed.as_deref());
    }

    fn check_firmware(&self, item: &mut Item) {
        item.installed = if item.title.starts_with("BIOS") {
            Some(self.bios.clone())
        } else if item.title.contains("MCU") {
            self.controller.clone()
        } else {
            // The laptop's own name says nothing about the part.
            let mut words = item.title.split(['_', ' ']).map(str::to_lowercase);
            let part = words.find(|w| w.len() > 1 && !["asus", "rog", "tuf"].contains(&w.as_str())).unwrap_or_default();
            self.firmware.iter().find(|(n, _)| !part.is_empty() && n.to_lowercase().contains(&part)).map(|(_, v)| v.rsplit('.').next().unwrap_or(v).to_owned())
        };
        item.status = compare(&item.version, item.installed.as_deref());
    }
}

fn first_word(title: &str) -> Option<String> {
    title.split_whitespace().next().filter(|w| w.len() > 2).map(str::to_lowercase)
}

/// "G614PH.316" gives the model and the BIOS number.
fn board(version: &str) -> Option<(&str, &str)> {
    let (model, bios) = version.trim().split_once('.')?;
    let plain = !model.is_empty() && model.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    plain.then_some((model, bios))
}

/// Asks ASUS and compares. Takes a few seconds.
pub fn check() -> Result<Updates> {
    let version = system::read_registry(HKEY_LOCAL_MACHINE, r"HARDWARE\DESCRIPTION\System\BIOS", "BIOSVersion").unwrap_or_default();
    let Some((model, bios)) = board(&version) else {
        return Err("This laptop does not tell its ASUS model name.".into());
    };
    let rog = if system::model().contains("ROG") { "&systemCode=rog" } else { "" };
    let ask = |page: &str, more: &str| -> Result<Value> {
        let path = format!("/support/webapi/product/{page}?website=global&model={model}&cpu={model}{more}{rog}");
        let answer = read_answer(&fetch("ASUS's server", SERVER, &path, true)?.body)?;
        // ASUS's server sometimes keeps an empty answer. An unknown value makes it look again.
        if has_items(&answer) { Ok(answer) } else { read_answer(&fetch("ASUS's server", SERVER, &format!("{path}&tag={}", std::process::id() % 90 + 10), true)?.body) }
    };
    let (firmware, drivers, local) = std::thread::scope(|s| {
        let (firmware, drivers) = (s.spawn(|| ask("GetPDBIOS", "")), s.spawn(|| ask("GetPDDrivers", "&osid=52")));
        let local = Local::read(bios);
        let failed = || Err("The check for updates stopped.".into());
        (firmware.join().unwrap_or_else(|_| failed()), drivers.join().unwrap_or_else(|_| failed()), local)
    });
    let (firmware, drivers) = (firmware?, drivers?);
    if !has_items(&firmware) && !has_items(&drivers) {
        return Err(format!("ASUS lists no updates for the model {model}."));
    }
    Ok(sort(&firmware, &drivers, &local, staged))
}

fn sort(firmware: &Value, drivers: &Value, local: &Local, staged: impl Fn(&[&str]) -> Vec<String>) -> Updates {
    let mut updates = Updates { bios: read_items(firmware, local), drivers: read_items(drivers, local) };
    updates.bios.iter_mut().for_each(|i| local.check_firmware(i));
    updates.bios.iter_mut().for_each(|i| i.firmware = true);
    // The same BIOS comes a second time as a file for the menu before Windows starts.
    let version = updates.bios.iter().find(|i| i.title.starts_with("BIOS") && crate::install::can_install(i)).map(|i| i.version.clone());
    updates.bios.retain(|i| !i.title.starts_with("BIOS") || crate::install::can_install(i) || version.as_ref() != Some(&i.version));
    updates.drivers.iter_mut().for_each(|i| local.check_driver(i, &staged));
    updates
}

fn read_answer(text: &[u8]) -> Result<Value> {
    serde_json::from_slice(text).map_err(|_| "ASUS's server gave an answer that GMatrix does not understand.".into())
}
fn has_items(answer: &Value) -> bool {
    answer["Result"]["Obj"].as_array().is_some_and(|o| !o.is_empty())
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

struct Handle(*mut std::ffi::c_void);
impl Handle {
    fn new(raw: *mut std::ffi::c_void, who: &str) -> Result<Self> {
        if raw.is_null() { Err(unreachable(who)) } else { Ok(Self(raw)) }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn unreachable(who: &str) -> String {
    format!("{who} could not be reached. Check the internet connection.")
}

pub(crate) struct Answer {
    pub body: Vec<u8>,
    /// Where the server sends visitors instead. Only filled when that is not followed.
    pub moved_to: String,
}

/// Gets a small file over HTTPS. `who` is the server's name in messages.
pub(crate) fn fetch(who: &str, server: &str, path: &str, follow: bool) -> Result<Answer> {
    const LIMIT: usize = 64 << 20;
    let mut body = vec![];
    let moved_to = get(who, server, path, follow, &mut |part, _| {
        body.extend_from_slice(part);
        if body.len() > LIMIT { Err(unreachable(who)) } else { Ok(()) }
    })?;
    Ok(Answer { body, moved_to })
}

type Taker<'a> = &'a mut dyn FnMut(&[u8], Option<u64>) -> Result<()>;

/// Hands over a file piece by piece, with its full length if the server tells it.
pub(crate) fn get(who: &str, server: &str, path: &str, follow: bool, take: Taker) -> Result<String> {
    let failed = || Err(unreachable(who));
    unsafe {
        let session = Handle::new(WinHttpOpen(wide("Mozilla/5.0").as_ptr(), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, ptr::null(), ptr::null(), 0), who)?;
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 10_000, 20_000);
        let connection = Handle::new(WinHttpConnect(session.0, wide(server).as_ptr(), 443, 0), who)?;
        let (verb, path) = (wide("GET"), wide(path));
        let request = Handle::new(WinHttpOpenRequest(connection.0, verb.as_ptr(), path.as_ptr(), ptr::null(), ptr::null(), ptr::null(), WINHTTP_FLAG_SECURE), who)?;
        if !follow {
            let off = WINHTTP_DISABLE_REDIRECTS;
            WinHttpSetOption(request.0, WINHTTP_OPTION_DISABLE_FEATURE, (&raw const off).cast(), 4);
        }
        if WinHttpSendRequest(request.0, ptr::null(), 0, ptr::null(), 0, 0, 0) == 0 || WinHttpReceiveResponse(request.0, ptr::null_mut()) == 0 {
            return failed();
        }
        let number = |what: u32| {
            let (mut value, mut size) = (0u32, mem::size_of::<u32>() as u32);
            let ok = WinHttpQueryHeaders(request.0, what | WINHTTP_QUERY_FLAG_NUMBER, ptr::null(), (&raw mut value).cast(), &mut size, ptr::null_mut());
            (ok != 0).then_some(value)
        };
        let code = number(WINHTTP_QUERY_STATUS_CODE).unwrap_or(0);
        if !follow && matches!(code, 301 | 302 | 303 | 307 | 308) {
            let mut text = [0u16; 1024];
            let mut size = mem::size_of_val(&text) as u32;
            let ok = WinHttpQueryHeaders(request.0, WINHTTP_QUERY_LOCATION, ptr::null(), text.as_mut_ptr().cast(), &mut size, ptr::null_mut());
            let moved_to = if ok != 0 { String::from_utf16_lossy(&text[..size as usize / 2]) } else { String::new() };
            return Ok(moved_to);
        }
        if code != 200 {
            return Err(format!("{who} answered with error {code}. Try again later."));
        }
        let length = number(WINHTTP_QUERY_CONTENT_LENGTH);
        let (mut done, mut part) = (0, vec![0u8; 64 << 10]);
        loop {
            let mut read = 0;
            if WinHttpReadData(request.0, part.as_mut_ptr().cast(), part.len() as u32, &mut read) == 0 {
                return failed();
            }
            if read == 0 {
                // A connection that breaks early must not pass for a whole file.
                return if length.is_some_and(|l| l as u64 != done) { failed() } else { Ok(String::new()) };
            }
            done += read as u64;
            take(&part[..read as usize], length.map(u64::from))?;
        }
    }
}

/// The ids of all devices, or only of those here now.
fn device_ids(present: bool) -> Vec<String> {
    let filter = if present { CM_GETIDLIST_FILTER_PRESENT } else { 0 };
    let mut length = 0;
    unsafe {
        if CM_Get_Device_ID_List_SizeW(&mut length, ptr::null(), filter) != 0 {
            return vec![];
        }
        // Room for a device that arrives in between.
        let mut buffer = vec![0u16; length as usize + 1024];
        if CM_Get_Device_ID_ListW(ptr::null(), buffer.as_mut_ptr(), buffer.len() as u32, filter) != 0 {
            return vec![];
        }
        strings(&buffer)
    }
}
fn strings(buffer: &[u16]) -> Vec<String> {
    buffer.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
}

struct Device(u32);
impl Device {
    fn find(id: &str) -> Option<Self> {
        let mut device = 0;
        (unsafe { CM_Locate_DevNodeW(&mut device, wide(id).as_ptr(), CM_LOCATE_DEVNODE_PHANTOM) } == 0).then_some(Self(device))
    }
    fn list(&self, key: &DEVPROPKEY) -> Vec<String> {
        let mut buffer = vec![0u16; 1024];
        for _ in 0..2 {
            let (mut kind, mut bytes) = (0, buffer.len() as u32 * 2);
            match unsafe { CM_Get_DevNode_PropertyW(self.0, key, &mut kind, buffer.as_mut_ptr().cast(), &mut bytes, 0) } {
                0 => return strings(&buffer[..bytes as usize / 2]),
                CR_BUFFER_SMALL => buffer.resize(bytes as usize / 2 + 1, 0),
                _ => break,
            }
        }
        vec![]
    }
    fn text(&self, key: &DEVPROPKEY) -> Option<String> {
        self.list(key).into_iter().next()
    }
}

/// "oem12.inf:PCI\VEN_10DE&DEV_1,Section,date,1.2.3" names an add-on of a driver.
fn extension(entry: &str) -> Option<Driver> {
    let mut parts = entry.split_once(':')?.1.split(',');
    let (hardware, version) = (parts.next()?, parts.next_back()?);
    numbers(version)?;
    Some(Driver { hardware: vec![without_revision(hardware)], version: version.into(), name: entry.into(), extension: true })
}

fn subkeys(root: HKEY, path: &str) -> Vec<String> {
    let mut key = ptr::null_mut();
    let mut names = vec![];
    unsafe {
        if RegOpenKeyExW(root, wide(path).as_ptr(), 0, KEY_READ, &mut key) != 0 {
            return names;
        }
        for i in 0.. {
            let (mut name, mut length) = ([0u16; 256], 256);
            if RegEnumKeyExW(key, i, name.as_mut_ptr(), &mut length, ptr::null(), ptr::null_mut(), ptr::null_mut(), ptr::null_mut()) != 0 {
                break;
            }
            names.push(String::from_utf16_lossy(&name[..length as usize]));
        }
        RegCloseKey(key);
    }
    names
}

impl Local {
    fn read(bios: &str) -> Self {
        let mut local = Local { bios: bios.into(), ..Default::default() };
        let present: HashSet<String> = device_ids(true).into_iter().collect();
        // The dedicated GPU is gone from Windows' list while it is turned off, but its driver still matters.
        let off = device_ids(false).into_iter().filter(|id| id.starts_with(r"PCI\") && !present.contains(id));
        for (id, here) in present.iter().map(|i| (i.clone(), true)).chain(off.map(|i| (i, false))) {
            let Some(device) = Device::find(&id) else { continue };
            let hardware: Vec<String> = device.list(&DEVPKEY_Device_HardwareIds).iter().map(|h| without_revision(h)).collect();
            if !here && hardware.iter().any(|h| local.hardware.contains(h)) {
                continue;
            }
            local.hardware.extend(hardware.iter().cloned());
            local.drivers.extend(device.list(&DEVPKEY_Device_ExtendedConfigurationIds).iter().filter_map(|e| extension(e)));
            let Some(version) = device.text(&DEVPKEY_Device_DriverVersion) else { continue };
            let name = device.text(&DEVPKEY_Device_DeviceDesc).unwrap_or_default();
            if id.starts_with(r"UEFI\RES") && !name.contains("UEFI") && device.text(&DEVPKEY_Device_DriverProvider).is_some_and(|p| p != "Microsoft") {
                local.firmware.push((name.clone(), version.clone()));
            }
            local.drivers.push(Driver { hardware, version, name, extension: false });
        }
        for name in subkeys(HKEY_LOCAL_MACHINE, r"SOFTWARE\ASUS") {
            if let Some(version) = system::read_registry(HKEY_LOCAL_MACHINE, &format!(r"SOFTWARE\ASUS\{name}"), "DisplayVersion") {
                local.packages.push((name, version));
            }
        }
        // Add-ons such as Dolby's are named in Windows' list, too.
        local.packages.extend(local.drivers.iter().filter(|d| d.extension).map(|d| (d.name.clone(), d.version.clone())));
        const STORE: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";
        local.store = subkeys(HKEY_CURRENT_USER, STORE);
        let controller = |name| system::read_registry(HKEY_LOCAL_MACHINE, r"SOFTWARE\ASUS\FWVersion\ROGMCUFW", name);
        local.controller = controller("Main FW version").or_else(|| controller("FW version")).and_then(|v| v.rsplit('.').next().map(str::to_owned));
        local
    }
}

fn driver_file_version(text: &str) -> Option<&str> {
    let line = text.lines().find(|l| l.trim_start().to_lowercase().starts_with("driverver"))?;
    let version = line.split_once('=')?.1.split_once(',')?.1.split(';').next()?.trim();
    numbers(version).map(|_| version)
}

/// Versions of the drivers Windows keeps for these devices.
fn staged(hardware: &[&str]) -> Vec<String> {
    if hardware.is_empty() {
        return vec![];
    }
    let folder = Path::new(&std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())).join("INF");
    let files = fs::read_dir(folder).into_iter().flatten().flatten().filter(|f| {
        let name = f.file_name().to_string_lossy().to_lowercase();
        name.starts_with("oem") && name.ends_with(".inf") && f.metadata().is_ok_and(|m| m.len() < 4 << 20)
    });
    let read = |f: fs::DirEntry| {
        let bytes = fs::read(f.path()).ok()?;
        let text = match bytes.strip_prefix(&[0xff, 0xfe]) {
            Some(rest) => String::from_utf16_lossy(&rest.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()),
            None => String::from_utf8_lossy(&bytes).into_owned(),
        };
        let upper = text.to_uppercase();
        hardware.iter().any(|h| upper.contains(h)).then(|| driver_file_version(&text).map(str::to_owned)).flatten()
    };
    files.filter_map(read).collect()
}

/// For the user's eyes only. It goes nowhere else.
pub fn serial_number() -> Option<String> {
    let windows = wmi::WMIConnection::new().ok()?;
    let answer: Vec<HashMap<String, wmi::Variant>> = windows.raw_query("SELECT SerialNumber FROM Win32_BIOS").ok()?;
    match answer.into_iter().next()?.remove("SerialNumber")? {
        wmi::Variant::String(s) => Some(s.trim().to_owned()).filter(|s| !s.is_empty()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn file(title: &str, version: &str, hardware: &[&str]) -> Value {
        let ids: Vec<Value> = hardware.iter().map(|h| json!({ "hardwareid": h })).collect();
        json!({ "Title": title, "Version": version, "ReleaseDate": "2026/01/02", "HardwareInfoList": ids,
            "DownloadUrl": { "Global": "https://dlcdnets.asus.com/pub/file.exe" } })
    }
    fn answer(files: Vec<Value>) -> Value {
        json!({ "Result": { "Obj": [{ "Name": "Group", "Files": files }] } })
    }
    fn driver(hardware: &str, version: &str) -> Driver {
        Driver { hardware: vec![without_revision(hardware)], version: version.into(), ..Default::default() }
    }
    fn laptop(drivers: Vec<Driver>) -> Local {
        let hardware = drivers.iter().flat_map(|d| d.hardware.clone()).collect();
        Local { bios: "310".into(), hardware, drivers, ..Default::default() }
    }
    fn drivers(files: Vec<Value>, local: &Local) -> Vec<Item> {
        sort(&Value::Null, &answer(files), local, |_| vec![]).drivers
    }

    #[test]
    fn versions_are_compared_by_number() {
        assert_eq!(compare("3.5.10", Some("3.5.9")), Status::New);
        assert_eq!(compare("1168.020.0729.2024", Some("1168.20.729.2024")), Status::Updated);
        assert_eq!(compare("1.2.0.0", Some("1.2")), Status::Updated);
        assert_eq!(compare("316", Some("310")), Status::New);
        assert_eq!(compare("0003", None), Status::Unknown);
        let nvidia = |here: &str| Item::sample("NVIDIA", "32.0.15.9613", Some(here), Status::Updated).is_older();
        assert!(nvidia("32.0.16.2147") && !nvidia("32.0.15.9613") && !nvidia("Installed"));
        assert_eq!(board("G614PH.316"), Some(("G614PH", "316")));
        assert_eq!(board("a&b=c.316"), None, "nothing strange goes into the address");
    }

    #[test]
    fn only_the_file_for_this_laptop_counts() {
        let local = laptop(vec![driver(r"PCI\VEN_2&DEV_2&SUBSYS_1&REV_05", "5.0"), driver(r"PCI\VEN_3&DEV_3", "10.1")]);
        let items = drivers(
            vec![
                file("Realtek Audio", "V9.0", &[r"PCI\VEN_1&DEV_1"]),
                file("Realtek Audio", "V6.0", &[r"pci\ven_2&dev_2&subsys_1&REV_01"]),
                file("Realtek Audio", "V5.5", &[r"PCI\VEN_2&DEV_2&SUBSYS_1"]),
                file("NumberPad", "V2", &[r"PCI\VEN_1&DEV_1"]),
                file("Realtek LAN Driver", "V1168.2", &[r"PCI\VEN_3&DEV_3"]),
                file("Realtek LAN Driver", "V10.1", &[r"PCI\VEN_3&DEV_3"]),
                file("MyASUS", "V1", &[]),
                file("Armoury Crate Installer", "V1", &[]),
            ],
            &local,
        );
        let got: Vec<_> = items.iter().map(|i| (i.title.as_str(), i.version.as_str(), i.installed.as_deref(), i.status)).collect();
        assert_eq!(got, [
            ("Realtek Audio", "6.0", Some("5.0"), Status::New),
            ("NumberPad", "2", None, Status::NotHere),
            ("Realtek LAN Driver", "10.1", Some("10.1"), Status::Updated),
        ]);
    }

    #[test]
    fn a_driver_that_windows_only_keeps_is_found() {
        let mut local = laptop(vec![]);
        local.hardware.insert(r"PCI\VEN_10DE&DEV_1".into());
        let files = answer(vec![file("NVIDIA", "V32.5", &[r"PCI\VEN_10DE&DEV_1"])]);
        let staged = |ids: &[&str]| {
            assert_eq!(ids, [r"PCI\VEN_10DE&DEV_1"]);
            vec!["31.9".to_owned(), "32.5".to_owned(), "32.1".to_owned()]
        };
        let item = sort(&Value::Null, &files, &local, staged).drivers.remove(0);
        assert_eq!((item.installed.as_deref(), item.status), (Some("32.5"), Status::Updated));
        assert_eq!(driver_file_version("[Version]\r\nDriverVer = 06/10/2026, 32.0.15.9613 ; x\r\n"), Some("32.0.15.9613"));
        let add_on = extension(r"oem5.inf:PCI\VEN_1&DEV_2&REV_3,Section,01/02/2026,1.2.3").unwrap();
        assert_eq!((add_on.hardware[0].as_str(), add_on.version.as_str()), (r"PCI\VEN_1&DEV_2", "1.2.3"));
    }

    #[test]
    fn apps_and_firmware_are_checked_their_own_way() {
        let mut local = laptop(vec![]);
        local.packages = vec![("Dolby_Atmos_driver".into(), "10.4".into()), ("Dolby other".into(), "3.0".into())];
        local.store = vec!["RealtekSemiconductorCorp.RealtekAudioControl_1".into()];
        local.firmware = vec![("ROG ASUS Touchpad Firmware".into(), "13.0.0.2".into())];
        let items = drivers(
            vec![file("Dolby Atmos driver", "V10.8", &[]), file("Realtek Console", "latest version at the MS store", &[]), file("GlideX", "latest version at the MS store", &[])],
            &local,
        );
        assert_eq!(items.iter().map(|i| i.status).collect::<Vec<_>>(), [Status::New, Status::Updated, Status::Unknown]);
        let files = answer(vec![file("BIOS for ASUS EZ Flash Utility", "316", &[]), file("Touch_Pad_FW Firmware", "0003", &[]), file("ROG ASMEDIA FW update", "V25.1", &[])]);
        let updates = sort(&files, &Value::Null, &local, |_| vec![]);
        assert_eq!(updates.bios.iter().map(|i| i.status).collect::<Vec<_>>(), [Status::New, Status::New, Status::Unknown]);
        assert_eq!(updates.count(), 2);
    }

    #[test]
    fn only_links_of_asus_and_its_store_are_opened() {
        assert!(trusted("https://dlcdnets.asus.com/pub/a.exe") && trusted("https://www.microsoft.com/store/apps/x"));
        for bad in ["http://dlcdnets.asus.com/a", "https://asus.com.evil.net/a", "https://evil.net/.asus.com", "file:///c:/a.exe", "https://evilasus.com/", ""] {
            assert!(!trusted(bad), "{bad}");
        }
    }

    /// Asks ASUS for real: `cargo test --lib asks_asus -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn asks_asus() {
        let updates = check().unwrap();
        for i in updates.bios.iter().chain(&updates.drivers) {
            println!("{:9} | {} | {} | {} | here: {}", format!("{:?}", i.status), i.category, i.title, i.version, i.installed.as_deref().unwrap_or("-"));
        }
        assert!(!updates.bios.is_empty());
        assert!(serial_number().is_some(), "the serial number can be read");
    }
}
