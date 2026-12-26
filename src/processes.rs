//! Running apps: who uses memory and the NVIDIA GPU, and stopping them.
use crate::Result;
use std::collections::{HashMap, HashSet};
use sysinfo::{Pid, System};
use windows_sys::Win32::{
    Foundation::CloseHandle,
    System::{
        ProcessStatus::EmptyWorkingSet,
        Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA},
    },
};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct App {
    pub name: String,
    pub pids: Vec<u32>,
    pub memory: u64,
    pub on_gpu: bool,
}

/// Parts of Windows and of GMatrix that must never be stopped from here.
const KEEP: [&str; 25] = [
    "system", "registry", "smss.exe", "csrss.exe", "wininit.exe", "winlogon.exe", "services.exe", "lsass.exe", "svchost.exe",
    "dwm.exe", "explorer.exe", "fontdrvhost.exe", "sihost.exe", "ctfmon.exe", "taskhostw.exe", "runtimebroker.exe",
    "shellexperiencehost.exe", "startmenuexperiencehost.exe", "searchhost.exe", "textinputhost.exe", "applicationframehost.exe",
    "nvcontainer.exe", "conhost.exe", "gmatrix.exe", "g-matrix.exe",
];
pub fn is_protected(name: &str) -> bool {
    KEEP.contains(&name.to_ascii_lowercase().as_str())
}

/// Apps the user can stop, grouped by program, largest first.
pub fn list(system: &System, gpu: &HashSet<u32>) -> Vec<App> {
    let windows = std::env::var("SystemRoot").unwrap_or_default().to_ascii_lowercase();
    let mut apps: HashMap<String, App> = HashMap::new();
    for (pid, process) in system.processes() {
        let name = process.name().to_string_lossy().into_owned();
        // Without a path the process belongs to Windows or another user.
        let Some(exe) = process.exe() else { continue };
        if is_protected(&name) || exe.to_string_lossy().to_ascii_lowercase().starts_with(&windows) {
            continue;
        }
        let app = apps.entry(name.to_ascii_lowercase()).or_insert_with(|| App { name, ..Default::default() });
        app.pids.push(pid.as_u32());
        app.memory += process.memory();
        app.on_gpu |= gpu.contains(&pid.as_u32());
    }
    let mut apps: Vec<_> = apps.into_values().collect();
    apps.sort_by_key(|a| std::cmp::Reverse(a.memory));
    apps
}

/// Stops the processes, checking each still has the expected name.
pub fn stop(system: &System, app: &App) -> Result<()> {
    if is_protected(&app.name) {
        return Err(format!("{} is part of Windows and was left running.", app.name));
    }
    let mut stopped = 0;
    for pid in &app.pids {
        if let Some(p) = system.process(Pid::from_u32(*pid)) {
            if p.name().to_string_lossy().eq_ignore_ascii_case(&app.name) && p.kill() {
                stopped += 1;
            }
        }
    }
    if stopped > 0 { Ok(()) } else { Err(format!("Windows did not allow {} to be stopped.", app.name)) }
}

/// Asks Windows to move unused memory of running apps to standby. Nothing is closed.
pub fn trim(system: &System) -> usize {
    let mut n = 0;
    for pid in system.processes().keys() {
        unsafe {
            let handle = OpenProcess(PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid.as_u32());
            if !handle.is_null() {
                n += (EmptyWorkingSet(handle) != 0) as usize;
                CloseHandle(handle);
            }
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_parts_are_never_stopped() {
        let app = App { name: "Explorer.EXE".into(), pids: vec![4], ..Default::default() };
        assert!(stop(&System::new().unwrap(), &app).is_err());
        assert!(!is_protected("game.exe"));
    }
}
