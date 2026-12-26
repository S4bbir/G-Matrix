//! Changes the safe settings on this laptop, checks each one, and puts them back.
//! No power limits, fan curves, charge limit, graphics mode or clocks.
//! Run with: cargo run --release --example live_test
use g_matrix::{
    aura::{Effect, Lighting},
    service::{Command, Service, Snapshot},
    tuning, visual::Visual, windows_power::{self, PowerMode},
};
use std::{thread::sleep, time::Duration};

struct Test {
    service: Service,
    failed: u32,
}
impl Test {
    /// Sends a command, waits, then compares what the laptop reports.
    fn step(&mut self, name: &str, command: Command, check: impl Fn(&Snapshot) -> (bool, String)) {
        let before = self.service.snapshot().message.number;
        self.service.handle(command);
        sleep(Duration::from_millis(1500));
        let message = self.service.snapshot().message.clone();
        let refused = message.number != before && message.error;
        self.service.refresh(true);
        let (ok, seen) = check(self.service.snapshot());
        let good = ok && !refused;
        let drive = self.service.snapshot().overdrive;
        self.failed += !good as u32;
        println!("{} {name}: {seen}, overdrive {drive:?}{}", if good { "PASS" } else { "FAIL" }, if refused { format!(" | {}", message.text) } else { String::new() });
    }
}

fn main() {
    let folder = std::env::temp_dir().join(format!("gmatrix-live-{}", std::process::id()));
    let mut service = Service::new(false, folder.join("config.json"));
    service.refresh(true);
    let start = service.snapshot().clone();
    if let Some(rival) = start.rival {
        eprintln!("Nothing was changed: {rival} is running. Close it first.");
        std::process::exit(2);
    }
    let (hz, light) = (start.panel.as_ref().map(|p| p.hz), start.screen_brightness);
    let power = windows_power::power_mode();
    println!("Before: {hz:?} Hz, screen brightness {light:?}, overdrive {:?}, Windows power mode {power:?}", start.overdrive);
    let mut t = Test { service, failed: 0 };

    // The firmware cannot say which mode is on, so the fans are the evidence.
    let mut speeds = vec![];
    for (id, name, wanted) in [
        (tuning::SILENT, "Silent", PowerMode::Efficiency),
        (tuning::PERFORMANCE, "Performance", PowerMode::Balanced),
        (tuning::TURBO, "Turbo", PowerMode::Performance),
    ] {
        t.service.handle(Command::SetMode(id));
        sleep(Duration::from_secs(8));
        t.step(name, Command::SetSyncPowerMode(true), |s| {
            let now = windows_power::power_mode();
            (s.active() == Some(id) && now == Some(wanted), format!("shown {:?}, Windows {now:?}, CPU {:?} C, fans {:?}", s.active(), s.cpu_temp, s.fans))
        });
        speeds.push(t.service.snapshot().fans.iter().flatten().sum::<u32>());
    }
    let louder = speeds[2] > speeds[0];
    t.failed += !louder as u32;
    println!("{} Turbo fans faster than Silent: {speeds:?} RPM in total", if louder { "PASS" } else { "FAIL" });
    if let Some(p) = power {
        println!("Windows power mode restored: {:?}", windows_power::set_power_mode(p));
    }
    if let Some(now) = light {
        let other = if now > 60 { now - 30 } else { now + 30 };
        for (name, v) in [("Screen brightness", other), ("Screen brightness restored", now)] {
            t.step(name, Command::SetScreenBrightness(v), |_| {
                let seen = g_matrix::visual::brightness();
                (seen == Some(v), format!("wanted {v}, reads {seen:?}"))
            });
        }
    }
    if let Some(now) = hz {
        let other = start.panel.iter().flat_map(|p| &p.rates).copied().find(|r| *r >= 59 && *r != now);
        for (name, v) in other.map(|o| ("Refresh rate", o)).into_iter().chain([("Refresh rate restored", now)]) {
            t.step(name, Command::SetRefreshRate(v), |s| {
                let seen = s.panel.as_ref().map(|p| p.hz);
                (seen == Some(v), format!("wanted {v}, reads {seen:?}"))
            });
        }
    }
    for v in [Visual::Vivid, Visual::Default] {
        t.step("Color preset", Command::SetVisual(v), |s| (s.config.visual == v, format!("{} accepted (look at the screen)", v.name())));
    }
    // The keyboard cannot report its light, so only acceptance is checked. Blue is G-Helper's saved color.
    let blue = Lighting { effect: Effect::Static, brightness: 3, colors: [[5, 10, 255]; 4], ..Default::default() };
    let red = Lighting { colors: [[255, 0, 0]; 4], ..blue };
    for (name, l) in [("red", red), ("four zones", Lighting { effect: Effect::Zones, brightness: 3, ..Default::default() }), ("rainbow", Lighting { effect: Effect::Rainbow, ..blue }), ("dim red", Lighting { brightness: 1, ..red }), ("blue again", blue)] {
        t.step("Keyboard", Command::SetLighting(l), |s| (s.config.lighting == l, format!("{name} accepted (look at the keyboard)")));
        sleep(Duration::from_secs(1));
    }
    let end = t.service.snapshot();
    println!("After: overdrive {:?}, {:?} Hz, screen brightness {:?}, Windows power mode {:?}", end.overdrive, end.panel.as_ref().map(|p| p.hz), end.screen_brightness, windows_power::power_mode());
    let _ = std::fs::remove_dir_all(folder);
    t.failed += (end.overdrive != start.overdrive) as u32;
    println!("{} failed", t.failed);
    std::process::exit((t.failed > 0) as i32);
}
