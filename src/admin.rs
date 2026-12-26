//! The few changes that need administrator rights.
//!
//! GMatrix itself runs without them. Each change starts a second copy of the program that
//! Windows asks the user to approve, does one thing and exits.
use crate::{Result, tuning::{CORE_OFFSET, MEMORY_OFFSET}};
use nvml_wrapper::Nvml;
use std::{mem, os::windows::process::CommandExt, process::Command, ptr};
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_CANCELLED, GetLastError, HANDLE},
    System::{
        Services::*,
        Threading::{GetExitCodeProcess, WaitForSingleObject},
    },
    UI::Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW},
};

pub const ASUS_SERVICES: [&str; 17] = [
    "ArmouryCrateControlInterface", "ArmouryCrateProArtService", "ArmouryCrateSEService", "ArmouryCrateService", "AsHidService",
    "ASUSOptimization", "AsusAppService", "ASUSLinkNear", "ASUSLinkRemote", "ASUSSoftwareManager", "ASUSLiveUpdateAgent",
    "ASUSSwitch", "ASUSSystemAnalysis", "ASUSSystemDiagnosis", "ASUSXGMobileService", "AsusCertService", "LightingService",
];

/// NVIDIA's background services. Its driver works without them.
pub const NVIDIA_SERVICES: [&str; 2] = ["NvContainerLocalSystem", "NVDisplay.ContainerLocalSystem"];

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// ASUS background services that are installed, and whether each is running.
pub fn asus_services() -> Vec<(&'static str, bool)> {
    installed(&ASUS_SERVICES)
}
pub fn nvidia_services() -> Vec<(&'static str, bool)> {
    installed(&NVIDIA_SERVICES)
}
fn installed(names: &[&'static str]) -> Vec<(&'static str, bool)> {
    unsafe {
        let manager = OpenSCManagerW(ptr::null(), ptr::null(), SC_MANAGER_CONNECT);
        if manager.is_null() {
            return vec![];
        }
        let found = names.iter().copied().filter_map(|name| {
            let service = OpenServiceW(manager, wide(name).as_ptr(), SERVICE_QUERY_STATUS);
            if service.is_null() {
                return None;
            }
            let mut status: SERVICE_STATUS = mem::zeroed();
            let ok = QueryServiceStatus(service, &mut status);
            CloseServiceHandle(service);
            Some((name, ok != 0 && status.dwCurrentState == SERVICE_RUNNING))
        });
        let found = found.collect();
        CloseServiceHandle(manager);
        found
    }
}

/// Runs one administrator task and waits for it.
pub fn request(args: &[String]) -> Result<()> {
    let process = start(args)?;
    unsafe {
        let mut code = 1;
        WaitForSingleObject(process, 60_000);
        GetExitCodeProcess(process, &mut code);
        CloseHandle(process);
        if code == 0 { Ok(()) } else { Err("The change was approved, but the system did not accept it.".into()) }
    }
}

/// Starts the program that counts frames for this one. It runs until this one ends.
pub fn count_frames() -> Result<()> {
    let process = start(&["fps".into(), std::process::id().to_string()])?;
    unsafe { CloseHandle(process) };
    Ok(())
}

/// Returns once the user has answered Windows' question.
fn start(args: &[String]) -> Result<HANDLE> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let (file, verb, args) = (wide(&exe.to_string_lossy()), wide("runas"), wide(&format!("--admin {}", args.join(" "))));
    unsafe {
        let mut info: SHELLEXECUTEINFOW = mem::zeroed();
        info.cbSize = mem::size_of_val(&info) as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS;
        info.lpVerb = verb.as_ptr();
        info.lpFile = file.as_ptr();
        info.lpParameters = args.as_ptr();
        if ShellExecuteExW(&mut info) == 0 {
            return Err(match GetLastError() {
                ERROR_CANCELLED => "Windows needs your approval for this change, so nothing was changed.".into(),
                e => format!("The administrator task could not start (error {e})."),
            });
        }
        Ok(info.hProcess)
    }
}

fn service(args: &[&str]) -> bool {
    Command::new("sc.exe").args(args).creation_flags(0x0800_0000).status().is_ok_and(|s| s.success())
}

fn clocks(core: i32, memory: i32) -> std::result::Result<(), nvml_wrapper::error::NvmlError> {
    let nvml = Nvml::init()?;
    let device = nvml.device_by_index(0)?;
    device.set_gpc_clock_vf_offset(core.clamp(*CORE_OFFSET.start(), *CORE_OFFSET.end()))?;
    device.set_mem_clock_vf_offset(memory.clamp(*MEMORY_OFFSET.start(), *MEMORY_OFFSET.end()))
}

/// The administrator side. Only accepts these exact tasks and known service names.
pub fn run(args: &[String]) -> bool {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    match args.as_slice() {
        ["clocks", core, memory] => match (core.parse(), memory.parse()) {
            (Ok(core), Ok(memory)) => clocks(core, memory).is_ok(),
            _ => false,
        },
        ["fps", owner] => owner.parse().is_ok_and(crate::fps::count_for),
        ["stop-services", names @ ..] => names.iter().filter(|n| ASUS_SERVICES.contains(n)).fold(true, |ok, n| {
            let stopped = service(&["stop", n]);
            // Manual, not disabled, so ASUS's own software can still start them.
            service(&["config", n, "start=", "demand"]) && stopped && ok
        }),
        ["start-services", names @ ..] => names
            .iter()
            .filter(|n| ASUS_SERVICES.contains(n))
            .fold(true, |ok, n| service(&["config", n, "start=", "auto"]) && service(&["start", n]) && ok),
        // The start type stays as it is, so a restart always brings them back.
        ["stop-nvidia"] => NVIDIA_SERVICES.iter().fold(true, |ok, n| service(&["stop", n]) && ok),
        ["start-nvidia"] => NVIDIA_SERVICES.iter().fold(true, |ok, n| service(&["start", n]) && ok),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn unknown_tasks_are_refused() {
        assert!(!super::run(&["format".into()]));
        assert!(!super::run(&["clocks".into(), "x".into(), "1".into()]));
    }
}
