//! The page that sets up the real-time monitor.
use super::{App, icons::Icon, overlay::{self, Part, Readings}, theme::*, widgets::*};
use eframe::egui::{self, Align2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use gmatrix::{overlay::{Preset, SIZES, SIZE_STEP, Settings, Show}, service::{Command, Counting}};
use std::{path::PathBuf, time::Instant};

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

const KEYS: [(&str, &str); 5] = [
    ("Ctrl + Shift + Alt + O", "Show or hide the monitor"),
    ("Ctrl + Shift + Alt + drag", "Move it"),
    ("Ctrl + Shift + Alt + click", "Next preset"),
    ("Ctrl + Shift + Alt + wheel", "Change its size"),
    ("Ctrl + Shift + Alt + wheel click", "Usual size"),
];

/// A button that stays lit while it is on.
fn chip(ui: &mut Ui, r: Rect, name: &str, value: &str, on: bool) -> bool {
    let response = ui.interact(r, ui.scope_id().with(("chip", name)), Sense::click());
    let (hot, push) = (super::motion::heat(ui, &response), super::motion::press(ui, &response));
    let lit = super::motion::ease(ui.ctx(), response.id.with("on"), on);
    let (p, r) = (ui.painter(), r.translate(vec2(0.0, push)));
    tag(p, r, mix(mix(CARD, egui::Color32::from_rgb(44, 44, 44), hot), DEEP_RED, lit), Stroke::new(1.0, mix(mix(LINE, SOFT, hot), RED, lit)));
    let ink = mix(SOFT, TEXT, hot.max(lit));
    if value.is_empty() {
        text(p, r.center(), Align2::CENTER_CENTER, name, font(12.5), ink);
    } else {
        text(p, r.center() - vec2(0.0, 7.0), Align2::CENTER_CENTER, name, font(12.5), ink);
        text(p, r.center() + vec2(0.0, 8.0), Align2::CENTER_CENTER, value, font(10.5), MUTED);
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, name));
    if response.has_focus() {
        p.rect_stroke(r.expand(2.0), 0.0, Stroke::new(1.5, TEXT), StrokeKind::Outside);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Chips in rows of equal width. Returns the one that was pressed.
fn chips(ui: &mut Ui, items: &[(&str, &str, bool)], per_row: usize, height: f32) -> Option<usize> {
    let gap = 8.0;
    let rows = items.len().div_ceil(per_row);
    let (all, _) = ui.allocate_exact_size(vec2(ui.available_width(), rows as f32 * (height + gap) - gap), Sense::hover());
    let width = (all.width() - gap * (per_row - 1) as f32) / per_row as f32;
    let mut pressed = None;
    for (i, (name, value, on)) in items.iter().enumerate() {
        let at = all.min + vec2((i % per_row) as f32 * (width + gap), (i / per_row) as f32 * (height + gap));
        if chip(ui, Rect::from_min_size(at, vec2(width, height)), name, value, *on) {
            pressed = Some(i);
        }
    }
    pressed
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

        let (stage, _) = ui.allocate_exact_size(vec2(ui.available_width(), 132.0), Sense::hover());
        let readings = self.readings();
        let p = ui.painter().with_clip_rect(stage);
        down(&p, stage, egui::Color32::from_rgb(52, 58, 74), egui::Color32::from_rgb(24, 34, 30));
        p.rect_stroke(stage, 0.0, Stroke::new(1.0, LINE), StrokeKind::Inside);
        brackets(&p, stage, 7.0, Stroke::new(1.5, SOFT));
        // Drawn once out of sight to learn its size, so that a wide one still fits.
        let full = overlay::paint(&p.with_clip_rect(Rect::NOTHING), stage.min, &s, &readings);
        let fit = ((stage.width() - 30.0) / full.x).min((stage.height() - 44.0) / full.y).min(1.0);
        let shown = Settings { size: (s.size as f32 * fit) as u32, ..s.clone() };
        overlay::paint(&p, stage.center() - full * fit / 2.0 - vec2(0.0, 6.0), &shown, &readings);
        let note = if fit < 1.0 { "Preview, smaller than on your screen" } else { "Preview with this laptop's readings and a made-up frame rate" };
        text(&p, stage.center_bottom() - vec2(0.0, 13.0), Align2::CENTER_CENTER, note, font(11.0), SOFT);
        ui.add_space(12.0);

        section(ui, "Presets");
        let preset = s.preset();
        if let Some(i) = chips(ui, &Preset::ALL.map(|p| (p.name(), "", preset == Some(p))), 4, 30.0) {
            s.blocks = Preset::ALL[i].blocks();
        }
        ui.add_space(12.0);
        section(ui, "What it shows");
        let b = &mut s.blocks;
        let battery = match b.battery {
            Show::Never => "never",
            Show::OnBattery => "while on battery",
            Show::Always => "always",
        };
        let items = [
            ("FPS", "", b.fps),
            ("Temperatures", "", b.temperatures),
            ("Fan", "", b.fan),
            ("Chart", "", b.chart),
            ("Power", "", b.power),
            ("Load", "", b.load),
            ("RAM", "", b.memory),
            ("Battery", battery, b.battery != Show::Never),
            ("Labels", "", b.labels),
            ("Clocks", "", b.clocks),
        ];
        match chips(ui, &items, 5, 38.0) {
            Some(7) => b.battery = b.battery.next(),
            Some(i) => {
                let block = match i {
                    0 => &mut b.fps,
                    1 => &mut b.temperatures,
                    2 => &mut b.fan,
                    3 => &mut b.chart,
                    4 => &mut b.power,
                    5 => &mut b.load,
                    6 => &mut b.memory,
                    8 => &mut b.labels,
                    _ => &mut b.clocks,
                };
                *block = !*block;
            }
            None => {}
        }
        ui.add_space(12.0);

        let mut allow = false;
        ui.columns(2, |sides| {
            let ui = &mut sides[0];
            section(ui, "Look");
            framed(ui, |ui| {
                let (mut size, mut clear) = (s.size as i32, s.transparency as i32);
                slider(ui, "Size", &mut size, *SIZES.start() as i32..=*SIZES.end() as i32, SIZE_STEP as i32, |v| format!("{v}%"));
                slider(ui, "Transparency", &mut clear, 0..=100, 5, |v| format!("{v}%"));
                (s.size, s.transparency) = (size as u32, clear as u32);
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().interact_size = vec2(26.0, 26.0);
                    ui.label("CPU color");
                    ui.color_edit_button_srgb(&mut s.cpu);
                    ui.add_space(12.0);
                    ui.label("GPU color");
                    ui.color_edit_button_srgb(&mut s.gpu);
                    ui.add_space(12.0);
                    if button(ui, "Reset").clicked() {
                        let usual = Settings::default();
                        (s.cpu, s.gpu, s.size, s.transparency, s.place) = (usual.cpu, usual.gpu, usual.size, usual.transparency, usual.place);
                    }
                });
            });
            let ui = &mut sides[1];
            section(ui, "Shortcuts");
            framed(ui, |ui| {
                for (keys, what) in KEYS {
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 21.0), Sense::hover());
                    let half = r.width() * 0.56;
                    short(ui.painter(), r.left_center(), Align2::LEFT_CENTER, keys, bold(12.0), TEXT, half - 8.0);
                    short(ui.painter(), pos2(r.left() + half, r.center().y), Align2::LEFT_CENTER, what, font(12.5), SOFT, r.width() - half);
                }
                if gmatrix::overlay::HOTKEY_TAKEN.load(std::sync::atomic::Ordering::Relaxed) {
                    ui.colored_label(WARN, "Another app, such as G-Helper, uses Ctrl + Shift + Alt + O. It works here once you close that app.");
                }
            });
        });
        ui.add_space(12.0);
        if toggle_row(ui, "Overlay", "A window with live readings on top of games and apps. Clicks pass through it.", self.snap.overlay) {
            self.send(Command::SetOverlay(!self.snap.overlay));
        }
        if toggle_row(ui, "Overlay only in games", "Hides it unless a game from your library, or a full-screen one, is in front.", s.only_games) {
            s.only_games = !s.only_games;
        }
        if s.blocks.fps && self.snap.counting != Counting::On {
            let about = match self.snap.counting {
                Counting::Asking => "Waiting for your approval in the window that Windows opened.",
                Counting::Refused => "You did not approve it, so the monitor shows no frame rate.",
                _ => "Windows lets only administrators count a game's frames. It asks you once each time GMatrix runs.",
            };
            let waiting = self.snap.counting == Counting::Asking;
            row(ui, "Frame rate", about, 120.0, |ui| allow = ui.add_enabled_ui(!waiting, |ui| icon_button(ui, Icon::Shield, "Allow", false)).inner.clicked());
        }
        if allow {
            self.send(Command::CountFrames);
        }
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
}
