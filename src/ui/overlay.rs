//! The real-time monitor: a small window of its own that stays on top. It only reads.
use super::{theme::{self, *}, widgets::text};
use eframe::egui::{self, Align2, Sense, ViewportBuilder, ViewportCommand, pos2, vec2};
use g_matrix::{acpi::{Acpi, Driver, Fitted, id}, fans::{self, Fan}, gpu::{self, GpuMode}, sensors::{self, Sensors}, system};
use std::{sync::{Arc, Mutex}, thread, time::Duration};

type Lines = Vec<(&'static str, String)>;

struct Overlay(Arc<Mutex<Lines>>);

fn read(sensors: &mut Sensors, driver: Option<&Fitted<Driver>>) -> Lines {
    let cpu = sensors.cpu();
    let temp = driver.and_then(|d| d.value(id::CPU_TEMP)).filter(|t| (1..=120).contains(t)).map_or(String::new(), |t| format!("  {t} \u{b0}C"));
    let mut lines = vec![("CPU", format!("{:.0} %  {} MHz{temp}", cpu.load, cpu.mhz))];
    // Asking the dedicated GPU anything while it is off would wake it.
    if driver.and_then(|d| gpu::current(d)) != Some(GpuMode::Eco) {
        if let Some(g) = sensors.gpu(driver.and_then(|d| d.value(id::GPU_TEMP)).filter(|t| (1..=120).contains(t))) {
            let heat = if g.temp > 0 { format!("  {} \u{b0}C", g.temp) } else { String::new() };
            lines.push(if !g.nvidia { ("GPU", format!("{} %{heat}", g.load)) } else {("GPU", format!("{} %  {} MHz  {} \u{b0}C  {:.0} W", g.load, g.mhz, g.temp, g.watts))});
        }
    }
    let gib = (1u64 << 30) as f64;
    lines.push(("RAM", format!("{:.1} / {:.1} GB", cpu.memory_used as f64 / gib, cpu.memory_total as f64 / gib)));
    if let Some(d) = driver {
        let speeds: Vec<String> = Fan::ALL.iter().filter_map(|f| fans::speed(d, *f)).map(|v| v.to_string()).collect();
        lines.push(("FAN", format!("{} RPM", speeds.join("  "))));
    }
    if let Some(p) = sensors::battery().percent {
        lines.push(("BAT", format!("{p} %")));
    }
    lines
}

impl eframe::App for Overlay {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let lines = self.0.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let height = lines.len() as f32 * 20.0 + 14.0;
        ui.ctx().send_viewport_cmd(ViewportCommand::InnerSize(vec2(270.0, height)));
        let (r, _) = ui.allocate_exact_size(vec2(270.0, height), Sense::hover());
        let p = ui.painter();
        p.rect_filled(r, 0.0, BACK);
        p.rect_filled(egui::Rect::from_min_size(r.min, vec2(3.0, height)), 0.0, RED);
        for (i, (name, value)) in lines.iter().enumerate() {
            let y = r.top() + 17.0 + i as f32 * 20.0;
            text(p, pos2(r.left() + 14.0, y), Align2::LEFT_CENTER, name, bold(12.5), RED);
            text(p, pos2(r.left() + 52.0, y), Align2::LEFT_CENTER, value, font(12.5), TEXT);
        }
    }
}

pub fn run() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title("G-Matrix monitor")
            .with_inner_size([270.0, 114.0])
            .with_position([20.0, 20.0])
            .with_decorations(false)
            .with_always_on_top()
            .with_mouse_passthrough(true)
            .with_taskbar(false)
            .with_active(false)
            .with_resizable(false),
        ..Default::default()
    };
    eframe::run_native("G-Matrix monitor", options, Box::new(|cc| {
        theme::install(&cc.egui_ctx);
        let lines = Arc::new(Mutex::new(Lines::new()));
        let (shared, ctx) = (lines.clone(), cc.egui_ctx.clone());
        thread::spawn(move || {
            system::see_through("G-Matrix monitor", 215);
            let (mut sensors, driver) = (Sensors::default(), Fitted::open().ok());
            loop {
                let now = read(&mut sensors, driver.as_ref());
                *shared.lock().unwrap_or_else(|e| e.into_inner()) = now;
                ctx.request_repaint();
                thread::sleep(Duration::from_secs(1));
            }
        });
        Ok(Box::new(Overlay(lines)))
    }))
}
