//! The real-time monitor: a small window of its own that stays on top. It only reads.
use super::{theme::{self, *}, widgets::{mix, text}};
use eframe::egui::{self, Align2, Color32, Event, Painter, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Vec2, ViewportBuilder, ViewportCommand, pos2, vec2};
use gmatrix::{
    acpi::{Acpi, Driver, Fitted, id},
    config::Config,
    fans::{self, Fan},
    fps::Link,
    gpu::{self, GpuMode},
    overlay::{self, Front, Place, Settings, Show, Window},
    sensors::{self, Battery, Sensors},
};
use std::{collections::VecDeque, sync::{Arc, Mutex}, thread, time::{Duration, Instant}};

const TITLE: &str = "GMatrix monitor";
/// Seconds in the chart.
pub const CHART: usize = 60;

/// One processor or graphics card.
#[derive(Clone, Debug, Default)]
pub struct Part {
    pub name: String,
    pub temp: Option<u32>,
    pub fan: Option<u32>,
    pub watts: Option<f32>,
    pub load: f32,
    pub mhz: u32,
}
#[derive(Clone, Debug, Default)]
pub struct Readings {
    pub fps: Option<f32>,
    pub cpu: Part,
    /// `None` while the dedicated GPU is off.
    pub gpu: Option<Part>,
    pub third_fan: Option<u32>,
    /// In bytes.
    pub memory: u64,
    pub video_memory: Option<u64>,
    pub battery: Battery,
    /// Watts of the CPU and the GPU, the newest last.
    pub history: VecDeque<[f32; 2]>,
}
impl Readings {
    pub fn remember(&mut self) {
        self.history.push_back([self.cpu.watts.unwrap_or(0.0), self.gpu.as_ref().and_then(|g| g.watts).unwrap_or(0.0)]);
        while self.history.len() > CHART {
            self.history.pop_front();
        }
    }
}

/// "NVIDIA GeForce RTX 5060 Laptop GPU" becomes "RTX 5060".
pub fn short_name(name: &str) -> String {
    let dull = ["NVIDIA", "GEFORCE", "AMD", "INTEL(R)", "CORE(TM)", "CORE", "LAPTOP", "GPU", "CPU", "GRAPHICS", "PROCESSOR", "(TM)"];
    let end = name.find(" with ").or_else(|| name.find(" @ ")).unwrap_or(name.len());
    let words = name[..end].split_whitespace().filter(|w| !dull.contains(&w.to_uppercase().as_str()) && !w.ends_with("-Core"));
    words.map(|w| w.replace("(TM)", "").replace("(R)", "")).collect::<Vec<_>>().join(" ")
}

const PAD: Vec2 = Vec2::new(11.0, 7.0);
const ROW: f32 = 17.0;
const HEIGHT: f32 = ROW * 2.0 + PAD.y * 2.0;

/// Draws the monitor at `at` and returns its size.
pub fn paint(p: &Painter, at: Pos2, s: &Settings, r: &Readings) -> Vec2 {
    let scale = s.size as f32 / 100.0;
    let (cpu_color, gpu_color) = (rgb(s.cpu), rgb(s.gpu));
    let solid = 1.0 - s.transparency as f32 / 100.0;
    let back = [p.add(Shape::Noop), p.add(Shape::Noop)];
    let rows = [at.y + (PAD.y + ROW * 0.5) * scale, at.y + (PAD.y + ROW * 1.5) * scale];
    let write = |x: f32, y: f32, align: Align2, s: &str, size: f32, strong: bool, color: Color32| {
        let f = if strong { bold(size * scale) } else { font(size * scale) };
        // A dark edge keeps the text readable without a background.
        text(p, pos2(x, y) + Vec2::splat(scale), align, s, f.clone(), Color32::from_black_alpha(170));
        text(p, pos2(x, y), align, s, f, color)
    };
    // Every column has a fixed width, so nothing jumps when a number grows.
    let mut x = at.x + PAD.x * scale;
    let gap = 12.0 * scale;
    let value = |x: f32, y: f32, width: f32, number: Option<String>, unit: &str, color: Color32| {
        let right = x + width * scale;
        let Some(number) = number else {
            write(right, y, Align2::RIGHT_CENTER, "\u{2013}", 12.5, false, MUTED);
            return;
        };
        let u = write(right, y, Align2::RIGHT_CENTER, unit, 9.5, false, mix(color, SOFT, 0.55));
        write(u.left() - 2.0 * scale, y, Align2::RIGHT_CENTER, &number, 12.5, true, color);
    };
    let b = &s.blocks;
    if b.fps {
        let middle = x + 22.0 * scale;
        let fps = r.fps.filter(|f| *f >= 1.0).map_or("\u{2013}".into(), |f| format!("{f:.0}"));
        write(middle, at.y + (PAD.y + 12.0) * scale, Align2::CENTER_CENTER, &fps, 22.0, true, TEXT);
        write(middle, at.y + (PAD.y + 29.0) * scale, Align2::CENTER_CENTER, "FPS", 9.0, false, SOFT);
        x += 44.0 * scale + gap;
    }
    let parts = [(Some(&r.cpu), cpu_color, "CPU"), (r.gpu.as_ref(), gpu_color, "GPU")];
    let mut widest = x;
    for ((part, color, usual), y) in parts.iter().zip(rows) {
        let name = part.filter(|g| b.labels && !g.name.is_empty()).map_or(usual.to_string(), |g| short_name(&g.name));
        widest = widest.max(write(x, y, Align2::LEFT_CENTER, &name, 11.5, true, *color).right());
        if part.is_none() {
            write(x + 28.0 * scale, y, Align2::LEFT_CENTER, "off", 11.0, false, MUTED);
            widest = widest.max(x + 46.0 * scale);
        }
    }
    x = widest + gap;
    type Column = (bool, f32, &'static str, fn(&Part) -> Option<String>);
    let columns: [Column; 5] = [
        (b.temperatures, 34.0, "\u{b0}C", |g| g.temp.map(|t| t.to_string())),
        (b.fan, 54.0, "rpm", |g| g.fan.map(|f| f.to_string())),
        (b.load, 34.0, "%", |g| Some(format!("{:.0}", g.load))),
        (b.clocks, 58.0, "MHz", |g| Some(g.mhz).filter(|m| *m > 0).map(|m| m.to_string())),
        (b.power, 44.0, "W", |g| g.watts.map(|w| format!("{w:.0}"))),
    ];
    for (on, width, unit, get) in columns {
        if !on {
            continue;
        }
        for ((part, color, _), y) in parts.iter().zip(rows) {
            if let Some(part) = part {
                value(x, y, width, get(part), unit, *color);
            }
        }
        x += width * scale;
        if unit == "%" {
            // A thin bar beside the number.
            x += 6.0 * scale;
            for ((part, color, _), y) in parts.iter().zip(rows) {
                let bar = Rect::from_min_size(pos2(x, y - 5.0 * scale), vec2(4.0, 10.0) * scale);
                p.rect_filled(bar, 0.0, Color32::from_white_alpha(40));
                let full = part.map_or(0.0, |g| g.load.clamp(0.0, 100.0) / 100.0);
                p.rect_filled(Rect::from_min_max(pos2(bar.left(), bar.bottom() - bar.height() * full), bar.max), 0.0, *color);
            }
            x += 4.0 * scale;
        }
        x += gap;
        if unit == "rpm" && let Some(speed) = r.third_fan {
            write(x + 46.0 * scale, rows[0], Align2::RIGHT_CENTER, "SYS fan", 9.5, false, SOFT);
            value(x, rows[1], 46.0, Some(speed.to_string()), "rpm", SOFT);
            x += 46.0 * scale + gap;
        }
    }
    if b.chart {
        let area = Rect::from_min_max(pos2(x, at.y + PAD.y * scale), pos2(x + 84.0 * scale, at.y + (HEIGHT - PAD.y) * scale));
        p.rect_filled(area, 0.0, Color32::from_black_alpha(70));
        p.line_segment([area.left_bottom(), area.right_bottom()], Stroke::new(scale, Color32::from_white_alpha(60)));
        let top = r.history.iter().flatten().fold(20.0f32, |a, b| a.max(*b)) * 1.1;
        for (i, color) in [cpu_color, gpu_color].into_iter().enumerate() {
            let points = r.history.iter().rev().enumerate().map(|(n, w)| {
                pos2(area.right() - n as f32 / (CHART - 1) as f32 * area.width(), area.bottom() - w[i] / top * area.height())
            });
            p.add(Shape::line(points.collect(), Stroke::new(1.4 * scale, color)));
        }
        x = area.right() + gap;
    }
    let gigabytes = |bytes: u64| format!("{:.1}", bytes as f64 / (1u64 << 30) as f64);
    if b.memory {
        for (name, amount, y) in [("RAM", Some(r.memory), rows[0]), ("VRAM", r.video_memory, rows[1])] {
            write(x, y, Align2::LEFT_CENTER, name, 9.5, false, SOFT);
            value(x, y, 78.0, amount.map(gigabytes), "GB", TEXT);
        }
        x += 78.0 * scale + gap;
    }
    let battery = match b.battery {
        Show::Never => false,
        Show::OnBattery => !r.battery.plugged_in,
        Show::Always => true,
    };
    if battery && let Some(percent) = r.battery.percent {
        let color = if percent <= 20 { WARN } else { TEXT };
        write(x, rows[0], Align2::LEFT_CENTER, "BAT", 9.5, false, SOFT);
        value(x, rows[0], 60.0, Some(percent.to_string()), "%", color);
        value(x, rows[1], 60.0, (r.battery.watts != 0.0).then(|| format!("{:+.1}", r.battery.watts)), "W", SOFT);
        x += 60.0 * scale + gap;
    }
    let size = vec2(x - gap + PAD.x * scale - at.x, HEIGHT * scale);
    let all = Rect::from_min_size(at, size);
    p.set(back[0], Shape::rect_filled(all, 0.0, BACK.gamma_multiply(solid)));
    p.set(back[1], Shape::rect_filled(Rect::from_min_size(at, vec2(2.5 * scale, size.y)), 0.0, accent().gamma_multiply(solid.max(0.35))));
    size
}

fn rgb([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}

struct State {
    settings: Settings,
    readings: Readings,
    /// Ctrl, Shift and Alt are held and the mouse is on the monitor.
    reachable: bool,
}
type Shared = Arc<Mutex<State>>;
struct Overlay(Shared);

fn with<T>(shared: &Shared, f: impl FnOnce(&mut State) -> T) -> T {
    f(&mut shared.lock().unwrap_or_else(|e| e.into_inner()))
}

impl eframe::App for Overlay {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4]
    }
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        // Plain events, because egui takes the wheel with Ctrl for zooming.
        let events = ui.input(|i| i.events.clone());
        for event in events {
            let steps = match event {
                Event::MouseWheel { delta, .. } if delta.y != 0.0 => delta.y.signum() as i32,
                Event::PointerButton { button: egui::PointerButton::Middle, pressed: true, .. } => 0,
                _ => continue,
            };
            let new = Settings::change(&Settings::path(), |s| if steps == 0 { s.size = 100 } else { s.resize(steps) });
            with(&self.0, |state| state.settings = new);
        }
        let (settings, readings, reachable) = with(&self.0, |s| (s.settings.clone(), s.readings.clone(), s.reachable));
        let size = paint(ui.painter(), Pos2::ZERO, &settings, &readings);
        if reachable {
            ui.painter().rect_stroke(Rect::from_min_size(Pos2::ZERO, size), 0.0, Stroke::new(1.5, accent()), StrokeKind::Inside);
        }
        ui.allocate_exact_size(size, Sense::hover());
        if (ui.ctx().content_rect().size() - size).abs().max_elem() > 0.6 {
            ui.ctx().send_viewport_cmd(ViewportCommand::InnerSize(size));
        }
    }
}

fn read(sensors: &mut Sensors, driver: Option<&Fitted<Driver>>, r: &mut Readings) {
    let warm = |id| driver.and_then(|d| d.value(id)).filter(|t| (1..=120).contains(t));
    let speed = |fan| driver.and_then(|d| fans::speed(d, fan));
    let cpu = sensors.cpu();
    r.cpu = Part {
        temp: warm(id::CPU_TEMP).map(u32::from),
        fan: speed(Fan::Cpu),
        watts: sensors.cpu_watts(),
        load: cpu.load,
        mhz: cpu.mhz,
        name: cpu.name,
    };
    // Asking the dedicated GPU anything while it is off would wake it.
    let off = driver.and_then(|d| gpu::current(d)) == Some(GpuMode::Eco);
    let card = if off { None } else { sensors.gpu(warm(id::GPU_TEMP)) };
    r.video_memory = card.as_ref().map(|g| g.memory_used).filter(|m| *m > 0);
    r.gpu = card.map(|g| Part {
        temp: Some(g.temp).filter(|t| *t > 0),
        fan: speed(Fan::Gpu),
        watts: g.nvidia.then_some(g.watts),
        load: g.load as f32,
        mhz: g.mhz,
        name: g.name,
    });
    r.third_fan = speed(Fan::Mid);
    r.memory = cpu.memory_used;
    r.battery = sensors::battery();
    r.remember();
}

/// Reads the laptop and the shared settings, and hides the monitor outside games if wanted.
fn keep_reading(shared: Shared, ctx: egui::Context, link: Option<Link>) {
    let (mut sensors, driver) = (Sensors::default(), Fitted::open().ok());
    let path = Settings::path();
    let changed = |path: &std::path::Path| std::fs::metadata(path).and_then(|m| m.modified()).ok();
    let (mut seen, mut seen_config, mut library) = (changed(&path), None, vec![]);
    let mut readings = Readings::default();
    for tick in 0u32.. {
        if changed(&path) != seen {
            seen = changed(&path);
            with(&shared, |s| s.settings = Settings::load(&path));
        }
        let settings = with(&shared, |s| s.settings.clone());
        let now = changed(&Config::path());
        if now != seen_config {
            seen_config = now;
            let config = Config::load(&Config::path()).0;
            library = config.games;
            theme::set_accent(&ctx, config.accent);
        }
        let front = Front::now();
        let shown = !settings.only_games || front.as_ref().is_some_and(|f| f.is_game(&library)) || with(&shared, |s| s.reachable);
        if let Some(window) = Window::find(TITLE) {
            window.show(shown);
        }
        if let Some(link) = link {
            let target = front.map(|f| f.process).filter(|_| shown && settings.blocks.fps).unwrap_or(0);
            link.watch(target);
            readings.fps = link.fps(target);
        }
        if shown && tick % 2 == 0 {
            read(&mut sensors, driver.as_ref(), &mut readings);
        } else if !shown {
            sensors.release_gpu();
        }
        with(&shared, |s| s.readings = readings.clone());
        ctx.request_repaint();
        thread::sleep(Duration::from_millis(500));
    }
}

/// Keeps the window at its place, and lets the mouse move it while Ctrl, Shift and Alt are held.
fn keep_in_place(shared: Shared, ctx: egui::Context) {
    let window = loop {
        if let Some(w) = Window::find(TITLE) {
            break w;
        }
        thread::sleep(Duration::from_millis(50));
    };
    // eframe sets its own window styles while the window opens.
    let opened = Instant::now();
    let (mut last, mut put_at) = (None, Instant::now());
    let mut drag: Option<((i32, i32), [i32; 4])> = None;
    loop {
        let keys = overlay::keys_held();
        let (x, y) = overlay::cursor();
        let [left, top, right, bottom] = window.rect();
        let over = (left..right).contains(&x) && (top..bottom).contains(&y);
        let reachable = keys && (over || drag.is_some());
        if with(&shared, |s| std::mem::replace(&mut s.reachable, reachable)) != reachable || opened.elapsed().as_secs() < 2 {
            window.set_clicks_through(!reachable);
            ctx.request_repaint();
        }
        match (drag, reachable && overlay::button_held()) {
            (None, true) => drag = Some(((x, y), [left, top, right, bottom])),
            (Some((from, start)), true) => window.put(start[0] + x - from.0, start[1] + y - from.1),
            (Some((from, _)), false) => {
                drag = None;
                let click = (x - from.0).abs() <= 5 && (y - from.1).abs() <= 5;
                let place = window.place();
                let new = Settings::change(&Settings::path(), |s| if click { s.next_preset() } else { s.place = Some(place) });
                with(&shared, |s| s.settings = new);
                ctx.request_repaint();
            }
            (None, false) => {
                let place = with(&shared, |s| s.settings.place).unwrap_or(Place { x: 20, y: 20, right: false });
                let now = Some((place, right - left, bottom - top));
                if now != last || put_at.elapsed().as_secs() >= 1 {
                    (last, put_at) = (now, Instant::now());
                    window.put_at(place);
                }
            }
        }
        thread::sleep(Duration::from_millis(if keys { 8 } else { 50 }));
    }
}

/// `owner` is the GMatrix whose frame counter this monitor may use.
pub fn run(owner: Option<u32>) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_title(TITLE)
            .with_inner_size([300.0, HEIGHT])
            .with_position([20.0, 20.0])
            .with_decorations(false)
            .with_transparent(true)
            .with_always_on_top()
            .with_mouse_passthrough(true)
            .with_taskbar(false)
            .with_active(false)
            .with_resizable(false),
        ..Default::default()
    };
    eframe::run_native(TITLE, options, Box::new(move |cc| {
        theme::install(&cc.egui_ctx);
        let settings = Settings::load(&Settings::path());
        let shared = Arc::new(Mutex::new(State { settings, readings: Readings::default(), reachable: false }));
        let (one, ctx) = (shared.clone(), cc.egui_ctx.clone());
        thread::spawn(move || keep_reading(one, ctx, owner.and_then(Link::open)));
        let (two, ctx) = (shared.clone(), cc.egui_ctx.clone());
        thread::spawn(move || keep_in_place(two, ctx));
        Ok(Box::new(Overlay(shared)))
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gmatrix::overlay::Preset;

    #[test]
    fn names_are_shortened() {
        for (long, short) in [
            ("NVIDIA GeForce RTX 5060 Laptop GPU", "RTX 5060"),
            ("AMD Ryzen 9 8940HX with Radeon Graphics", "Ryzen 9 8940HX"),
            ("Intel(R) Core(TM) Ultra 9 185H", "Ultra 9 185H"),
            ("AMD Radeon RX 7600S", "Radeon RX 7600S"),
        ] {
            assert_eq!(short_name(long), short);
        }
    }

    #[test]
    fn every_block_makes_the_monitor_wider() {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        let mut r = Readings { gpu: Some(Part::default()), battery: Battery { percent: Some(50), plugged_in: false, watts: -9.5 }, ..Default::default() };
        r.remember();
        let mut widths = vec![];
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            widths = Preset::ALL.iter().map(|preset| paint(ui.painter(), Pos2::ZERO, &Settings { blocks: preset.blocks(), ..Default::default() }, &r).x).collect();
            let double = paint(ui.painter(), Pos2::ZERO, &Settings { size: 200, ..Default::default() }, &Readings::default());
            assert_eq!(double.y, HEIGHT * 2.0);
        });
        output.drop_without_applying_deltas();
        assert!(widths.windows(2).all(|w| w[0] + 20.0 < w[1]), "{widths:?}");
    }
}
