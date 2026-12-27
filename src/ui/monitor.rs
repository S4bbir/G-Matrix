//! The page that sets up the real-time monitor.
use super::{App, icons::{self, Icon}, motion::{ease, heat, press}, overlay::{self, Part, Readings}, theme::*, widgets::*};
use eframe::egui::{self, Align2, Color32, Mesh, Painter, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder, WidgetInfo, pos2, vec2};
use gmatrix::{overlay::{Blocks, HOTKEY_TAKEN, Preset, SIZES, SIZE_STEP, Settings, Show}, service::{Command, Counting}};
use std::{path::PathBuf, sync::atomic::Ordering, time::Instant};

/// The monitor's settings as last read from their file.
pub struct Monitor {
    pub settings: Settings,
    read: Option<Instant>,
    /// Not set in tests, which must not touch the user's file.
    pub path: Option<PathBuf>,
}
impl Default for Monitor {
    fn default() -> Self {
        Self { settings: Settings::default(), read: None, path: (!cfg!(test)).then(Settings::path) }
    }
}

const GAP: f32 = 10.0;
const GOOD: Color32 = Color32::from_rgb(84, 214, 120);

/// Splits a row into equal parts.
fn split(r: Rect, count: usize) -> impl Iterator<Item = Rect> {
    let width = (r.width() - GAP * (count - 1) as f32) / count as f32;
    (0..count).map(move |i| Rect::from_min_size(pos2(r.left() + i as f32 * (width + GAP), r.top()), vec2(width, r.height())))
}

/// A line of hills, filled down to the bottom.
fn hills(p: &Painter, r: Rect, top: f32, rough: f32, seed: f32, color: Color32, foot: Color32) {
    let mut mesh = Mesh::default();
    const STEPS: u32 = 60;
    for i in 0..=STEPS {
        let t = i as f32 / STEPS as f32;
        let wave = (t * 9.0 + seed).sin() * 0.5 + (t * 23.0 + seed * 2.0).sin() * 0.3 + (t * 51.0 + seed * 3.0).sin() * 0.12;
        let x = egui::lerp(r.left()..=r.right(), t);
        mesh.colored_vertex(pos2(x, r.top() + r.height() * (top + rough * wave)), color);
        mesh.colored_vertex(pos2(x, r.bottom()), foot);
        if i > 0 {
            let at = i * 2;
            mesh.add_triangle(at - 2, at - 1, at);
            mesh.add_triangle(at - 1, at, at + 1);
        }
    }
    p.add(Shape::mesh(mesh));
}

/// A small landscape in place of a game.
fn scene(p: &Painter, r: Rect) {
    down(p, r, Color32::from_rgb(30, 32, 62), Color32::from_rgb(168, 72, 74));
    let sun = pos2(r.left() + r.width() * 0.72, r.top() + r.height() * 0.6);
    for (size, light) in [(46.0, 14), (36.0, 22), (27.0, 255)] {
        p.circle_filled(sun, size, Color32::from_rgba_unmultiplied(255, 170, 110, light));
    }
    hills(p, r, 0.62, 0.12, 1.3, Color32::from_rgb(86, 48, 78), Color32::from_rgb(60, 34, 60));
    hills(p, r, 0.74, 0.09, 4.1, Color32::from_rgb(46, 28, 52), Color32::from_rgb(30, 18, 36));
    hills(p, r, 0.88, 0.05, 7.7, Color32::from_rgb(20, 13, 24), Color32::from_rgb(12, 9, 14));
}

/// Marks a card as a control for the keyboard and for screen readers.
fn control(ui: &Ui, response: Response, role: Role, on: bool, name: &str) -> bool {
    response.widget_info(|| WidgetInfo::selected(role, true, on, name));
    if response.has_focus() {
        ui.painter().rect_stroke(response.rect.expand(2.0), 0.0, Stroke::new(1.5, TEXT), StrokeKind::Outside);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// A preset with a small picture of what it shows.
fn preset_card(ui: &mut Ui, r: Rect, preset: Preset, on: bool, usual: &Settings, readings: &Readings) -> bool {
    let response = ui.interact(r, ui.scope_id().with(("preset", preset.name())), Sense::click());
    let (lit, hot) = (ease(ui.ctx(), response.id.with("on"), on), heat(ui, &response));
    let p = ui.painter().with_clip_rect(r.expand(1.0).intersect(ui.clip_rect()));
    plate(&p, r, mix(mix(CARD, Color32::from_rgb(38, 38, 38), hot), tone(40, 20, 23), lit), Stroke::new(1.0, mix(mix(LINE, SOFT, hot * 0.6), accent(), lit)));
    let picture = Rect::from_min_max(r.min + vec2(10.0, 10.0), pos2(r.right() - 22.0, r.top() + 40.0));
    let small = Settings { blocks: Blocks { battery: Show::Never, ..preset.blocks() }, size: 30, transparency: 0, ..usual.clone() };
    overlay::paint(&p, picture.min + vec2(0.0, 6.0), &small, readings);
    let about = match preset {
        Preset::Light => "Frame rate, heat and power",
        Preset::Default => "Light with fans and a chart",
        Preset::Full => "Default with load",
        Preset::Complete => "Everything it can read",
    };
    let left = r.left() + 14.0;
    text(&p, pos2(left, r.top() + 50.0), Align2::LEFT_CENTER, preset.name(), bold(13.5), TEXT);
    short(&p, pos2(left, r.top() + 67.0), Align2::LEFT_CENTER, about, font(11.5), MUTED, r.width() - 28.0);
    control(ui, response, Role::RadioButton, on, preset.name())
}

/// One reading that can be on or off, with its value now.
fn block_tile(ui: &mut Ui, r: Rect, icon: Icon, name: &str, value: &str, on: bool) -> bool {
    let response = ui.interact(r, ui.scope_id().with(("block", name)), Sense::click());
    let (lit, hot, push) = (ease(ui.ctx(), response.id.with("on"), on), heat(ui, &response), press(ui, &response));
    let p = ui.painter();
    p.rect(r, 0.0, mix(WELL, mix(CARD, Color32::from_rgb(42, 42, 42), hot), 0.35 + 0.65 * lit.max(hot)), Stroke::new(1.0, mix(TRACK, SOFT, hot * 0.6)), StrokeKind::Inside);
    if lit > 0.0 {
        across(p, Rect::from_min_size(r.min, vec2(r.width() * 0.45, r.height())), accent().gamma_multiply(0.16 * lit), accent().gamma_multiply(0.0));
        let half = r.height() / 2.0 * lit;
        p.rect_filled(Rect::from_min_max(pos2(r.left(), r.center().y - half), pos2(r.left() + 3.0, r.center().y + half)), 0.0, accent());
    }
    let ink = mix(MUTED, TEXT, lit.max(hot * 0.6));
    icons::draw_scaled(p, pos2(r.left() + 24.0, r.center().y), 21.0, 1.0 - push * 0.12, icon, ink);
    let (left, width) = (r.left() + 44.0, r.width() - 66.0);
    short(p, pos2(left, r.center().y - 8.0), Align2::LEFT_CENTER, name, bold(12.5), ink, width);
    short(p, pos2(left, r.center().y + 9.0), Align2::LEFT_CENTER, value, font(11.5), MUTED, width);
    // A light that says whether it is shown.
    let lamp = pos2(r.right() - 13.0, r.center().y);
    p.circle_stroke(lamp, 4.0, Stroke::new(1.2, mix(LINE, accent(), lit)));
    p.circle_filled(lamp, 2.6 * lit, accent());
    control(ui, response, Role::CheckBox, on, name)
}

/// A key of the keyboard. Returns where it ends.
fn key(p: &Painter, left: f32, middle: f32, name: &str) -> f32 {
    let width = (p.layout_no_wrap(name.into(), bold(11.5), TEXT).size().x + 16.0).max(26.0);
    let r = Rect::from_min_size(pos2(left, middle - 11.0), vec2(width, 21.0));
    p.rect_filled(r.translate(vec2(0.0, 2.0)), 3.0, Color32::BLACK);
    p.rect(r, 3.0, Color32::from_rgb(50, 50, 50), Stroke::new(1.0, LINE), StrokeKind::Inside);
    text(p, r.center(), Align2::CENTER_CENTER, name, bold(11.5), TEXT);
    r.right()
}

fn card(ui: &Ui, r: Rect) {
    plate(ui.painter(), r, CARD, Stroke::new(1.0, TRACK));
}

impl App {
    /// What the monitor would show now, for the preview.
    fn readings(&self) -> Readings {
        let s = &self.snap;
        let mut r = Readings {
            fps: Some(144.0),
            cpu: Part { name: s.cpu.name.clone(), temp: s.cpu_temp.map(u32::from), fan: s.fans[0], watts: s.cpu_watts, load: s.cpu.load, mhz: s.cpu.mhz },
            gpu: s.gpu.as_ref().map(|g| Part {
                name: g.name.clone(),
                temp: Some(g.temp).filter(|t| *t > 0),
                fan: s.fans[1],
                watts: g.nvidia.then_some(g.watts),
                load: g.load as f32,
                mhz: g.mhz,
            }),
            third_fan: s.fans[2],
            memory: s.cpu.memory_used,
            video_memory: s.gpu.as_ref().map(|g| g.memory_used).filter(|m| *m > 0),
            battery: s.battery,
            ..Default::default()
        };
        r.history = s.history.iter().rev().take(overlay::CHART).rev().map(|h| [h.cpu_watts, h.gpu_watts]).collect();
        r
    }

    pub(super) fn overlay_page(&mut self, ui: &mut Ui) {
        if self.monitor.read.is_none_or(|t| t.elapsed().as_millis() > 700) && !ui.input(|i| i.pointer.any_down()) {
            // The monitor itself can change its place, size and preset.
            self.monitor.read = Some(Instant::now());
            if let Some(path) = &self.monitor.path {
                self.monitor.settings = Settings::load(path);
            }
        }
        let before = self.monitor.settings.clone();
        let mut s = before.clone();
        let readings = self.readings();

        let (top, _) = ui.allocate_exact_size(vec2(ui.available_width(), 174.0), Sense::hover());
        let switches = Rect::from_min_max(pos2(top.right() - 300.0, top.top()), top.max);
        stage(ui, Rect::from_min_max(top.min, pos2(switches.left() - GAP, top.bottom())), &s, &readings);
        self.overlay_switches(ui, switches, &mut s);
        ui.add_space(6.0);

        section(ui, "Presets");
        let (all, _) = ui.allocate_exact_size(vec2(ui.available_width(), 80.0), Sense::hover());
        let chosen = s.preset();
        for (r, preset) in split(all, 4).zip(Preset::ALL) {
            if preset_card(ui, r, preset, chosen == Some(preset), &before, &readings) {
                s.blocks = preset.blocks();
            }
        }
        ui.add_space(6.0);

        section(ui, "What it shows");
        block_tiles(ui, &mut s.blocks, &readings);
        ui.add_space(6.0);

        let (all, _) = ui.allocate_exact_size(vec2(ui.available_width(), 198.0), Sense::hover());
        let sides: Vec<Rect> = split(all, 2).collect();
        section_at(ui, sides[0].min, "Look");
        section_at(ui, sides[1].min, "Shortcuts");
        let below = |r: Rect| Rect::from_min_max(r.min + vec2(0.0, 32.0), r.max);
        look(ui, below(sides[0]), &mut s);
        shortcuts(ui, below(sides[1]));

        if s != before {
            if let Some(path) = &self.monitor.path {
                // Only what was changed here, so a move made in the meantime stays.
                Settings::change(path, |saved| {
                    let place = if s.place != before.place { s.place } else { saved.place };
                    *saved = Settings { place, ..s.clone() };
                });
            }
            self.monitor.settings = s;
        }
    }

    /// On or off, where, and the approval for the frame rate.
    fn overlay_switches(&mut self, ui: &mut Ui, r: Rect, s: &mut Settings) {
        card(ui, r);
        let height = r.height() / 3.0;
        let on = ease(ui.ctx(), ui.scope_id().with("overlay on"), self.snap.overlay);
        across(ui.painter(), Rect::from_min_size(r.min, vec2(r.width() * 0.6, height)), accent().gamma_multiply(0.22 * on), accent().gamma_multiply(0.0));
        let line = |ui: &Ui, i: usize, icon: Icon, name: &str, about: &str, spare: f32| {
            let part = Rect::from_min_size(r.min + vec2(0.0, height * i as f32), vec2(r.width(), height));
            let p = ui.painter();
            if i > 0 {
                p.hline(part.left() + 14.0..=part.right() - 14.0, part.top(), Stroke::new(1.0, TRACK));
            }
            icons::draw(p, pos2(part.left() + 26.0, part.center().y), 22.0, icon, SOFT);
            let left = part.left() + 48.0;
            let width = part.right() - spare - left;
            short(p, pos2(left, part.center().y - 9.0), Align2::LEFT_CENTER, name, bold(13.5), TEXT, width);
            short(p, pos2(left, part.center().y + 10.0), Align2::LEFT_CENTER, about, font(11.5), MUTED, width);
            part
        };
        let part = line(ui, 0, Icon::Gauge, "Overlay", if self.snap.overlay { "On top of your games" } else { "Hidden" }, 70.0);
        if toggle_at(ui, part.right_center() - vec2(16.0, 0.0), "Overlay", self.snap.overlay) {
            self.send(Command::SetOverlay(!self.snap.overlay));
        }
        let part = line(ui, 1, Icon::Library, "Only in games", if s.only_games { "Hidden everywhere else" } else { "Shown everywhere" }, 70.0);
        if toggle_at(ui, part.right_center() - vec2(16.0, 0.0), "Overlay only in games", s.only_games) {
            s.only_games = !s.only_games;
        }
        let (about, ask) = match self.snap.counting {
            _ if !s.blocks.fps => ("Not shown", false),
            Counting::On => ("Counting", false),
            Counting::Asking => ("Answer Windows' question", false),
            Counting::Refused => ("Not approved", true),
            Counting::Off => ("Needs your approval", true),
        };
        let part = line(ui, 2, Icon::Shield, "Frame rate", about, if ask { 104.0 } else { 40.0 });
        let end = part.right_center() - vec2(16.0, 0.0);
        if ask {
            let hint = "Windows lets only administrators count a game's frames. It asks you once each time GMatrix runs.";
            if button_at(ui, Rect::from_min_max(end - vec2(76.0, 14.0), end + vec2(0.0, 14.0)), "Allow").on_hover_text(hint).clicked() {
                self.send(Command::CountFrames);
            }
        } else if s.blocks.fps {
            ui.painter().circle_filled(end - vec2(6.0, 0.0), 4.5, if self.snap.counting == Counting::On { GOOD } else { WARN });
        }
    }
}

/// The monitor over a landscape.
fn stage(ui: &Ui, r: Rect, s: &Settings, readings: &Readings) {
    let p = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
    scene(&p, r);
    // Drawn once out of sight to learn its size, so that a wide one still fits.
    let full = overlay::paint(&p.with_clip_rect(Rect::NOTHING), r.min, s, readings);
    let fit = ((r.width() - 28.0) / full.x).min((r.height() - 28.0) / full.y).min(1.0);
    let shown = Settings { size: (s.size as f32 * fit) as u32, ..s.clone() };
    let right = s.place.is_some_and(|place| place.right);
    let at = if right { pos2(r.right() - 14.0 - full.x * fit, r.top() + 14.0) } else { r.min + vec2(14.0, 14.0) };
    overlay::paint(&p, at, &shown, readings);
    let note = if fit < 1.0 { "Preview, smaller than on your screen" } else { "Preview" };
    let words = p.layout_no_wrap(note.into(), font(11.0), SOFT);
    let label = Rect::from_min_size(r.left_bottom() + vec2(12.0, -30.0), words.size() + vec2(16.0, 6.0));
    p.rect_filled(label, 0.0, Color32::from_black_alpha(150));
    p.galley(label.min + vec2(8.0, 3.0), words, SOFT);
    p.rect_stroke(r, 0.0, Stroke::new(1.0, LINE), StrokeKind::Inside);
    brackets(&p, r.shrink(0.5), 10.0, Stroke::new(1.5, SOFT));
}

fn block_tiles(ui: &mut Ui, b: &mut Blocks, r: &Readings) {
    let pair = |get: &dyn Fn(&Part) -> Option<String>, unit: &str| {
        let all: Vec<String> = [Some(&r.cpu), r.gpu.as_ref()].into_iter().flatten().filter_map(get).collect();
        if all.is_empty() { "No reading".into() } else { format!("{} {unit}", all.join(" / ")) }
    };
    let gigabytes = |bytes: u64| format!("{:.1} GB", bytes as f64 / (1u64 << 30) as f64);
    let battery = match b.battery {
        Show::Never => "Never",
        Show::OnBattery => "While on battery",
        Show::Always => "Always",
    };
    let tiles: [(Icon, &str, String, bool); 10] = [
        (Icon::Film, "FPS", "Frames per second".into(), b.fps),
        (Icon::Heat, "Temperatures", pair(&|g| g.temp.map(|t| t.to_string()), "\u{b0}C"), b.temperatures),
        (Icon::Fan, "Fan", pair(&|g| g.fan.map(|f| f.to_string()), "rpm"), b.fan),
        (Icon::Plug, "Power", pair(&|g| g.watts.map(|w| format!("{w:.0}")), "W"), b.power),
        (Icon::Pulse, "Chart", "Power, last minute".into(), b.chart),
        (Icon::Gauge, "Load", pair(&|g| Some(format!("{:.0}", g.load)), "%"), b.load),
        (Icon::Performance, "Clocks", pair(&|g| Some(g.mhz).filter(|m| *m > 0).map(|m| m.to_string()), "MHz"), b.clocks),
        (Icon::Chip, "RAM", gigabytes(r.memory), b.memory),
        (Icon::Battery, "Battery", battery.into(), b.battery != Show::Never),
        (Icon::Menu, "Labels", "Names of CPU and GPU".into(), b.labels),
    ];
    let mut pressed = None;
    for (n, line) in tiles.chunks(5).enumerate() {
        let (all, _) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::hover());
        for (i, (place, (icon, name, value, on))) in split(all, 5).zip(line).enumerate() {
            if block_tile(ui, place, *icon, name, value, *on) {
                pressed = Some(n * 5 + i);
            }
        }
        ui.add_space(4.0);
    }
    let block = match pressed {
        None => return,
        Some(8) => return b.battery = b.battery.next(),
        Some(0) => &mut b.fps,
        Some(1) => &mut b.temperatures,
        Some(2) => &mut b.fan,
        Some(3) => &mut b.power,
        Some(4) => &mut b.chart,
        Some(5) => &mut b.load,
        Some(6) => &mut b.clocks,
        Some(7) => &mut b.memory,
        Some(_) => &mut b.labels,
    };
    *block = !*block;
}

fn look(ui: &mut Ui, r: Rect, s: &mut Settings) {
    card(ui, r);
    ui.scope_builder(UiBuilder::new().max_rect(r.shrink2(vec2(18.0, 12.0))), |ui| {
        let (mut size, mut clear) = (s.size as i32, s.transparency as i32);
        slider(ui, "Size", &mut size, *SIZES.start() as i32..=*SIZES.end() as i32, SIZE_STEP as i32, |v| format!("{v}%"));
        slider(ui, "Transparency", &mut clear, 0..=100, 5, |v| format!("{v}%"));
        (s.size, s.transparency) = (size as u32, clear as u32);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size = vec2(44.0, 24.0);
            ui.add_space(5.0);
            for (name, color) in [("CPU", &mut s.cpu), ("GPU", &mut s.gpu)] {
                ui.label(name);
                ui.color_edit_button_srgb(color);
                ui.add_space(14.0);
            }
            let end = ui.max_rect().right() - 5.0;
            let middle = ui.cursor().center().y.min(ui.max_rect().top() + 14.0);
            if button_at(ui, Rect::from_min_max(pos2(end - 92.0, middle - 14.0), pos2(end, middle + 14.0)), "Reset").clicked() {
                *s = Settings { blocks: s.blocks, only_games: s.only_games, ..Default::default() };
            }
        });
    });
}

fn shortcuts(ui: &mut Ui, r: Rect) {
    card(ui, r);
    let p = ui.painter();
    let (left, first) = (r.left() + 18.0, r.top() + 24.0);
    let mut x = left;
    for name in ["Ctrl", "Shift", "Alt"] {
        x = key(p, x, first, name) + 6.0;
    }
    text(p, pos2(x + 4.0, first), Align2::LEFT_CENTER, "hold these, then", font(12.5), MUTED);
    p.hline(left..=r.right() - 18.0, r.top() + 46.0, Stroke::new(1.0, TRACK));
    let half = (r.width() - 36.0) / 2.0;
    let all = [("O", "Show or hide"), ("Wheel", "Change its size"), ("Drag", "Move it"), ("Wheel click", "Usual size"), ("Click", "Next preset")];
    for (i, (name, what)) in all.into_iter().enumerate() {
        let at = pos2(left + (i % 2) as f32 * half, r.top() + 64.0 + (i / 2) as f32 * 31.0);
        let end = key(p, at.x, at.y, name);
        short(p, pos2(end + 9.0, at.y), Align2::LEFT_CENTER, what, font(12.5), SOFT, at.x + half - end - 14.0);
    }
    if HOTKEY_TAKEN.load(Ordering::Relaxed) {
        let at = pos2(left, r.bottom() - 14.0);
        short(p, at, Align2::LEFT_CENTER, "Another app, such as G-Helper, uses the O shortcut. Close it to use it here.", font(11.5), WARN, r.width() - 36.0);
    }
}
