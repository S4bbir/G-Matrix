//! Shows each new lighting effect for a moment, then puts the saved lighting back.
//! Refuses to run while another control app is open.
use g_matrix::{aura::{self, Effect, Lighting}, config::Config, gpu::GpuMode, lamps, painter::{Painter, Scene}, service::{Command, Service}, spectrum::Listener, system};
use std::{thread::sleep, time::{Duration, Instant}};

fn main() {
    let mut processes = g_matrix::sensors::Sensors::default().system;
    processes.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    if let Some(rival) = system::rival(&processes) {
        println!("{rival} is running. Nothing was changed.");
        std::process::exit(2);
    }
    let seconds = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(3);
    match aura::describe() {
        Ok(a) => println!("The keyboard answers: {:02X?}", &a[..24]),
        Err(e) => println!("FAIL no answer: {e}"),
    }
    let mut sound = Listener::default();
    let (from, mut most) = (Instant::now(), [0f32; 4]);
    while from.elapsed() < Duration::from_secs(2) {
        let l = sound.levels();
        (0..4).for_each(|i| most[i] = most[i].max(l[i]));
        sleep(Duration::from_millis(33));
    }
    println!("Listening to the speaker: {}, loudest bass to treble {most:.2?}", sound.is_listening());
    drop(sound);
    let red = Lighting { brightness: 3, colors: [[255, 0, 0], [0, 0, 255], [0, 255, 0], [255, 255, 255]], ..Default::default() };
    let mut failed = 0;
    for effect in [Effect::Static, Effect::Breathing, Effect::Rainbow, Effect::Zones, Effect::Gradient, Effect::Starry, Effect::Music, Effect::Static] {
        let light = Lighting { effect, ..red };
        let result = aura::apply(&light);
        let painter = effect.is_live().then(|| Painter::start(Scene { light, cpu_temp: 60, battery: 80, gpu: Some(GpuMode::Standard) }));
        sleep(Duration::from_secs(seconds));
        let error = result.err().or(painter.as_ref().and_then(|p| p.take_error()));
        failed += error.is_some() as u32;
        println!("{} {}", if error.is_none() { "sent" } else { "FAIL" }, effect.name());
        if let Some(e) = error { println!("     {e}"); }
    }
    // The same again through the service the window uses, with a settings file of its own.
    let own = std::env::temp_dir().join("gmatrix-light-test").join("config.json");
    let mut service = Service::new(false, own.clone());
    (0..3).for_each(|_| { service.refresh(true); sleep(Duration::from_millis(500)); });
    for effect in [Effect::Music, Effect::Rainbow, Effect::Ambient] {
        let before = service.snapshot().message.number;
        service.handle(Command::SetLighting(Lighting { effect, ..red }));
        for _ in 0..3 { sleep(Duration::from_secs(1)); service.refresh(true); }
        let s = service.snapshot();
        let good = s.config.lighting.effect == effect && (s.message.number == before || !s.message.error);
        // The window's preview must have real colors exactly when G-Matrix draws the effect.
        let good = good && g_matrix::painter::now().is_some() == effect.is_live();
        failed += !good as u32;
        println!("{} service {}, fans {:?}{}", if good { "PASS" } else { "FAIL" }, effect.name(), s.fans, if good { "" } else { &s.message.text });
    }
    drop(service);
    let _ = std::fs::remove_file(own);
    let saved = std::env::var("APPDATA").map(|a| std::path::Path::new(&a).join(r"G-Matrix\config.json")).map(|p| Config::load(&p).0.lighting).unwrap_or_default();
    println!("Released: {:?}; saved lighting ({}): {:?}", lamps::release(), saved.effect.name(), aura::apply(&saved));
    println!("{failed} failed");
}
