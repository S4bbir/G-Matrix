//! Windows' own power settings.
use crate::Result;
use serde::{Deserialize, Serialize};
use std::{ffi::c_void, os::windows::process::CommandExt, path::PathBuf, process::Command, ptr};
use windows_sys::{
    Win32::{
        Foundation::LocalFree,
        System::{LibraryLoader::{GetProcAddress, LoadLibraryW}, Power::*},
    },
    core::GUID,
};

/// The slider in Windows' power settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PowerMode {
    Efficiency,
    Balanced,
    Performance,
}
impl PowerMode {
    pub const ALL: [PowerMode; 3] = [PowerMode::Efficiency, PowerMode::Balanced, PowerMode::Performance];
    pub fn name(self) -> &'static str {
        match self {
            PowerMode::Efficiency => "Best power efficiency",
            PowerMode::Balanced => "Balanced",
            PowerMode::Performance => "Best performance",
        }
    }
    fn guid(self) -> GUID {
        GUID::from_u128(match self {
            PowerMode::Efficiency => 0x961cc777_2547_4f9d_8174_7d86181b8a7a,
            PowerMode::Balanced => 0,
            PowerMode::Performance => 0xded574b5_45a0_4f42_8737_46345c09c238,
        })
    }
}

const PROCESSOR: GUID = GUID::from_u128(0x54533251_82be_4824_96c1_47b60b740d00);
const BOOST: GUID = GUID::from_u128(0xbe337238_0d82_4146_a960_4f3749d470c7);
const BUTTONS: GUID = GUID::from_u128(0x4f971e89_eebd_4455_a8de_9e59040e7347);
const LID: GUID = GUID::from_u128(0x5ca83367_6e45_459f_a27b_476b1d01c936);
const PCIE: GUID = GUID::from_u128(0x501a4d13_42af_4429_9fd1_a8218c268e20);
const LINK_STATE: GUID = GUID::from_u128(0xee12f906_d277_404b_b6da_e5fa1a576df5);
const NO_GROUP: GUID = GUID::from_u128(0xfea3413e_7e05_4911_9a71_700331f1c294);
const STANDBY_NETWORK: GUID = GUID::from_u128(0xf15576e8_98b7_4186_b944_eafa664402d9);
const SLEEP: GUID = GUID::from_u128(0x238c9fa8_0aad_41ed_83f4_97be242c8f20);
const HIBERNATE_AFTER: GUID = GUID::from_u128(0x9d7815a6_7ee4_497e_8888_515a05f02364);

pub const BOOST_NAMES: [&str; 7] = [
    "Disabled",
    "Enabled",
    "Aggressive",
    "Efficient enabled",
    "Efficient aggressive",
    "Aggressive at guaranteed",
    "Efficient at guaranteed",
];

fn check(what: &str, code: u32) -> Result<()> {
    if code == 0 { Ok(()) } else { Err(format!("Windows could not change {what} (error {code}).")) }
}

fn library_function(name: &std::ffi::CStr) -> Option<unsafe extern "system" fn() -> isize> {
    let library: Vec<u16> = "powrprof.dll\0".encode_utf16().collect();
    unsafe { GetProcAddress(LoadLibraryW(library.as_ptr()), name.as_ptr() as *const u8) }
}

/// The mode the user chose. Windows can hold a different one for a while, so the one
/// in effect is only the fallback for older versions.
pub fn power_mode() -> Option<PowerMode> {
    let own = if crate::sensors::battery().plugged_in { c"PowerGetUserConfiguredACPowerMode" } else { c"PowerGetUserConfiguredDCPowerMode" };
    let f = library_function(own).or_else(|| library_function(c"PowerGetEffectiveOverlayScheme"))?;
    let f: unsafe extern "system" fn(*mut GUID) -> u32 = unsafe { std::mem::transmute(f) };
    let mut guid = GUID::from_u128(1);
    if unsafe { f(&mut guid) } != 0 {
        return None;
    }
    PowerMode::ALL.into_iter().find(|m| {
        let g = m.guid();
        (g.data1, g.data2, g.data3, g.data4) == (guid.data1, guid.data2, guid.data3, guid.data4)
    })
}

pub fn set_power_mode(mode: PowerMode) -> Result<()> {
    let f = library_function(c"PowerSetActiveOverlayScheme").ok_or("This Windows version has no power mode setting.")?;
    // Undocumented: takes the GUID by value, which the x64 ABI passes as a pointer.
    let f: unsafe extern "system" fn(GUID) -> u32 = unsafe { std::mem::transmute(f) };
    check("the power mode", unsafe { f(mode.guid()) })
}

fn with_scheme<T>(f: impl FnOnce(*const GUID) -> T) -> Option<T> {
    let mut scheme: *mut GUID = ptr::null_mut();
    unsafe {
        if PowerGetActiveScheme(ptr::null_mut(), &mut scheme) != 0 {
            return None;
        }
        let out = f(scheme);
        LocalFree(scheme as *mut c_void);
        Some(out)
    }
}

fn read_ac(group: &GUID, setting: &GUID) -> Option<u32> {
    with_scheme(|s| {
        let mut value = 0;
        (unsafe { PowerReadACValueIndex(ptr::null_mut(), s, group, setting, &mut value) } == 0).then_some(value)
    })?
}

fn read_dc(group: &GUID, setting: &GUID) -> Option<u32> {
    with_scheme(|s| {
        let mut value = 0;
        (unsafe { PowerReadDCValueIndex(ptr::null_mut(), s, group, setting, &mut value) } == 0).then_some(value)
    })?
}

fn write(group: &GUID, setting: &GUID, value: u32, on_battery_too: bool, what: &str) -> Result<()> {
    write_both(group, setting, Some(value), on_battery_too.then_some(value), what)
}
fn write_both(group: &GUID, setting: &GUID, plugged_in: Option<u32>, on_battery: Option<u32>, what: &str) -> Result<()> {
    let code = with_scheme(|s| unsafe {
        let mut code = 0;
        if let Some(value) = plugged_in {
            code = PowerWriteACValueIndex(ptr::null_mut(), s, group, setting, value);
        }
        if let Some(value) = on_battery.filter(|_| code == 0) {
            code = PowerWriteDCValueIndex(ptr::null_mut(), s, group, setting, value);
        }
        if code == 0 { PowerSetActiveScheme(ptr::null_mut(), s) } else { code }
    });
    check(what, code.unwrap_or(1))
}

pub fn cpu_boost() -> Option<u32> {
    read_ac(&PROCESSOR, &BOOST)
}
pub fn set_cpu_boost(value: u32) -> Result<()> {
    write(&PROCESSOR, &BOOST, value.min(6), true, "processor boost")
}
/// What closing the lid does while plugged in: 0 nothing, 1 sleep, 2 hibernate, 3 shut down.
pub fn lid_action() -> Option<u32> {
    read_ac(&BUTTONS, &LID)
}
pub fn set_lid_action(value: u32) -> Result<()> {
    write(&BUTTONS, &LID, value.min(3), false, "the lid setting")
}

/// PCI Express link saving while plugged in: 0 off, 1 moderate, 2 most.
pub fn link_saving() -> Option<u32> {
    read_ac(&PCIE, &LINK_STATE)
}
pub fn set_link_saving(value: u32) -> Result<()> {
    write(&PCIE, &LINK_STATE, value.min(2), false, "PCIe link saving")
}

fn capabilities() -> SYSTEM_POWER_CAPABILITIES {
    unsafe {
        let mut found = std::mem::zeroed();
        GetPwrCapabilities(&mut found);
        found
    }
}
/// The network during Modern Standby, plugged in and on battery: 0 off, 1 on, 2 Windows decides.
/// `None` on laptops with the older kind of sleep.
pub fn standby_network() -> Option<[u32; 2]> {
    if !capabilities().AoAc {
        return None;
    }
    Some([read_ac(&NO_GROUP, &STANDBY_NETWORK)?, read_dc(&NO_GROUP, &STANDBY_NETWORK)?])
}
pub fn set_standby_network([plugged_in, on_battery]: [u32; 2]) -> Result<()> {
    write_both(&NO_GROUP, &STANDBY_NETWORK, Some(plugged_in.min(2)), Some(on_battery.min(2)), "the network in standby")
}

/// Minutes of sleep on battery before the laptop hibernates; 0 is never. `None` if hibernation is off in Windows.
pub fn hibernate_after() -> Option<u32> {
    if !capabilities().HiberFilePresent {
        return None;
    }
    read_dc(&SLEEP, &HIBERNATE_AFTER).map(|s| if s >= i32::MAX as u32 { 0 } else { s / 60 })
}
pub fn set_hibernate_after(minutes: u32) -> Result<()> {
    write_both(&SLEEP, &HIBERNATE_AFTER, None, Some(minutes.min(7 * 24 * 60) * 60), "the time to hibernate")
}

/// Creates Windows' battery report and opens it.
pub fn battery_report() -> Result<()> {
    let file = PathBuf::from(std::env::var_os("TEMP").unwrap_or_default()).join("gmatrix-battery-report.html");
    let done = Command::new("powercfg").arg("/batteryreport").arg("/output").arg(&file).creation_flags(0x0800_0000).status();
    if !done.is_ok_and(|s| s.success()) {
        return Err("Windows could not create the battery report.".into());
    }
    Command::new("explorer").arg(file).spawn().map(|_| ()).map_err(|e| e.to_string())
}
