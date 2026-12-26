//! Command line companion to G-Matrix.
use g_matrix::{acpi::{Acpi, Fitted, id}, config::Config, fans::Fan, service::{Command, Service}};

const HELP: &str = "gmatrix-cli: control an ASUS gaming laptop from the terminal

  status          Show temperatures, fans and current settings (changes nothing)
  json            Show the raw values of known firmware settings (changes nothing)
  report          Show what this laptop supports, for a bug report (changes nothing)
  mode MODE       Set windows, silent, performance, turbo or a manual mode's name
  charge PERCENT  Stop charging at 40 to 100 percent
  selftest        Write the current overdrive and start-up sound values back unchanged";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["status"] => status(),
        ["json"] => json(),
        ["report"] => {
            let mut service = Service::new(true, Config::path());
            service.refresh(true);
            std::thread::sleep(std::time::Duration::from_millis(1200));
            service.refresh(true);
            print!("{}", service.report_text());
            Ok(())
        }
        ["mode", name] => {
            let config = Config::load(&Config::path()).0;
            match config.profiles.iter().find(|p| p.name.eq_ignore_ascii_case(name)) {
                Some(p) => change(Command::SetMode(p.id)),
                None => {
                    let names: Vec<&str> = config.profiles.iter().map(|p| p.name.as_str()).collect();
                    Err(format!("Choose one of: {}.", names.join(", ")))
                }
            }
        }
        ["charge", percent] => match percent.parse() {
            Ok(p @ 40..=100) => change(Command::SetChargeLimit(p)),
            _ => Err("Choose a limit from 40 to 100.".into()),
        },
        ["selftest"] => selftest(),
        _ => {
            println!("{HELP}");
            Ok(())
        }
    };
    if let Err(e) = result {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

fn status() -> g_matrix::Result<()> {
    let mut service = Service::new(true, Config::path());
    std::thread::sleep(std::time::Duration::from_millis(300));
    service.refresh(true);
    // The keyboard is looked for in the background.
    std::thread::sleep(std::time::Duration::from_millis(700));
    service.refresh(true);
    let s = service.snapshot();
    println!("Model          {}", s.model);
    if let Some(e) = &s.driver_error {
        println!("Driver         {e}");
    }
    println!("CPU            {} | {:.0}% | {} threads | {} C", s.cpu.name, s.cpu.load, s.cpu.threads, s.cpu_temp.unwrap_or(0));
    if let Some(g) = &s.gpu {
        println!("GPU            {} | {}% | {} MHz | {} C | {:.0} W", g.name, g.load, g.mhz, g.temp, g.watts);
    }
    for (fan, rpm) in Fan::ALL.iter().zip(s.fans) {
        println!("{:<14} {}", fan.name(), rpm.map_or("not present".into(), |r| format!("{r} RPM")));
    }
    println!("Mode           {}", match (s.active().and_then(|id| s.config.profile(id)), s.mode_supported) {
        (Some(p), _) => p.name.clone(),
        (None, true) => "not set by G-Matrix yet".into(),
        _ => "not supported".into(),
    });
    println!("Graphics       {}", s.gpu_mode.map_or("not supported", |m| m.name()));
    if let Some(p) = &s.panel {
        println!("Screen         {}x{} at {} Hz, rates {:?}, on {}", p.width, p.height, p.hz, p.rates, p.adapter);
    }
    println!("Overdrive      {:?}", s.overdrive);
    println!("Start-up sound {:?}", s.boot_sound);
    println!("Battery        {:?}% plugged in: {} {:.1} W", s.battery.percent, s.battery.plugged_in, s.battery.watts);
    println!("Keyboard light {}", format!("{:?}", s.lights));
    println!("Factory curves {} of 9", s.factory.len());
    println!("Other app      {}", s.rival.unwrap_or("none"));
    Ok(())
}

fn json() -> g_matrix::Result<()> {
    let driver = Fitted::open()?;
    let known = [
        ("performance_mode", id::PERFORMANCE_MODE), ("gpu_eco", id::GPU_ECO), ("gpu_mux", id::GPU_MUX),
        ("charge_limit", id::CHARGE_LIMIT), ("panel_overdrive", id::PANEL_OVERDRIVE), ("boot_sound", id::BOOT_SOUND),
        ("cpu_temp", id::CPU_TEMP), ("cpu_fan", id::CPU_FAN), ("gpu_fan", id::GPU_FAN), ("mid_fan", id::MID_FAN),
    ];
    let map: serde_json::Map<_, _> = known.iter().map(|(n, d)| (n.to_string(), driver.value(*d).into())).collect();
    println!("{}", serde_json::to_string_pretty(&map).map_err(|e| e.to_string())?);
    Ok(())
}

fn change(command: Command) -> g_matrix::Result<()> {
    let mut service = Service::new(false, Config::path());
    service.handle(command);
    let message = &service.snapshot().message;
    if message.error {
        return Err(message.text.clone());
    }
    println!("{}", message.text);
    Ok(())
}

/// Proves that writes reach the firmware without changing any setting.
fn selftest() -> g_matrix::Result<()> {
    let driver = Fitted::open()?;
    for (name, device) in [("Panel overdrive", id::PANEL_OVERDRIVE), ("Start-up sound", id::BOOT_SOUND)] {
        let Some(now) = driver.value(device) else {
            println!("{name}: not present");
            continue;
        };
        driver.set(device, now as u32)?;
        let after = driver.value(device);
        println!("{name}: wrote {now} back, reads {after:?}");
        if after != Some(now) {
            return Err(format!("{name} changed unexpectedly."));
        }
    }
    Ok(())
}
