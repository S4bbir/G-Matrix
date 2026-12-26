//! Special keys that arrive as Windows events. TUF, Zenbook, Vivobook and ProArt laptops send most
//! of theirs this way, and ASUS's Optimization service passes on those of ROG laptops.
use crate::{Result, aura::{Hotkey, key_code}};
use std::{sync::{Mutex, OnceLock, atomic::{AtomicBool, Ordering}}, thread, time::Duration};
use wmi::{Variant, WMIConnection};

type OnKey = Box<dyn Fn(Hotkey) + Send + Sync>;
static ON_KEY: Mutex<Option<OnKey>> = Mutex::new(None);
static LISTENING: AtomicBool = AtomicBool::new(false);
static PROBLEM: OnceLock<String> = OnceLock::new();

fn number(value: Variant) -> Option<u8> {
    match value {
        Variant::UI1(v) => Some(v),
        Variant::UI2(v) => v.try_into().ok(),
        Variant::UI4(v) => v.try_into().ok(),
        Variant::I2(v) => v.try_into().ok(),
        Variant::I4(v) => v.try_into().ok(),
        _ => None,
    }
}

fn wait_for_keys() -> std::result::Result<(), wmi::WMIError> {
    let windows = WMIConnection::with_namespace_path("ROOT\\WMI")?;
    for event in windows.exec_notification_query("SELECT * FROM AsusAtkWmiEvent")? {
        let key = event?.get_property("EventID").ok().and_then(number).and_then(key_code);
        if let (Some(key), Some(on_key)) = (key, ON_KEY.lock().unwrap_or_else(|e| e.into_inner()).as_ref()) {
            on_key(key);
        }
    }
    Ok(())
}

/// Calls `on_key` for each special key until `stop`. The thread behind it stays, because Windows
/// only lets go of it when an event arrives.
pub fn listen(on_key: impl Fn(Hotkey) + Send + Sync + 'static) {
    *ON_KEY.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(on_key));
    if LISTENING.swap(true, Ordering::Relaxed) {
        return;
    }
    thread::spawn(|| {
        loop {
            if let Err(e) = wait_for_keys() {
                let _ = PROBLEM.set(e.to_string());
            }
            thread::sleep(Duration::from_secs(10));
        }
    });
}

pub fn stop() {
    *ON_KEY.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// Whether Windows knows these events here, for the compatibility report.
pub fn check() -> Result<()> {
    if let Some(problem) = PROBLEM.get() {
        return Err(problem.clone());
    }
    // Windows' component system belongs to a thread, so this uses one of its own.
    let ask = || {
        let windows = WMIConnection::with_namespace_path("ROOT\\WMI").map_err(|e| e.to_string())?;
        windows.exec_notification_query("SELECT * FROM AsusAtkWmiEvent").map(|_| ()).map_err(|e| e.to_string())
    };
    thread::spawn(ask).join().unwrap_or_else(|_| Err("the check failed".into()))
}
