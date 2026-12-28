use super::{App, Page, Question, device::Tab, home::within, icons::{self, Icon}, theme::*, widgets::*};
use eframe::egui::{self, Align2, Color32, ComboBox, DragValue, Rect, Sense, Stroke, StrokeKind, TextEdit, Ui, pos2, vec2};
use gmatrix::{
    art,
    aura::{Effect, Lights},
    config::{Config, Game},
    input::{Input, MAX_STEPS, Step, key_name},
    service::Command,
    visual::Visual,
};
use std::{collections::{HashMap, HashSet}, sync::{Arc, Mutex}, time::Instant};

pub fn device_name(name: &str) -> String {
    if name.is_empty() { "ASUS device".into() } else { name.into() }
}
pub fn device_icon(name: &str) -> Icon {
    let name = name.to_lowercase();
    if name.contains("mouse") {
        Icon::Mouse
    } else if name.contains("headset") || name.contains("audio") {
        Icon::Sound
    } else if name.is_empty() || name.contains("keyboard") || name.contains("n-key") {
        Icon::Keyboard
    } else {
        Icon::Devices
    }
}

/// A large card with room for a picture. Returns whether it was clicked, and that room.
/// `opens` names the page behind the card, if it has one.
fn device_card(ui: &mut Ui, r: Rect, name: &str, state: &str, opens: Option<&str>) -> (bool, Rect) {
    let foot = 70.0;
    let sense = if opens.is_some() { Sense::click() } else { Sense::hover() };
    let response = ui.interact(r, ui.scope_id().with(("device card", name)), sense);
    let hot = if opens.is_some() { super::motion::heat(ui, &response) } else { 0.0 };
    let p = ui.painter();
    plate(p, r, mix(WELL, CARD, 0.4 + hot * 0.6), Stroke::new(1.0, mix(TRACK, accent(), hot)));
    let line = r.bottom() - foot;
    p.line_segment([pos2(r.left() + 1.0, line), pos2(r.right() - 1.0, line)], Stroke::new(1.0, TRACK));
    // The red edge grows along the bottom under the pointer.
    let edge = Rect::from_min_size(pos2(r.left(), r.bottom() - 2.0), vec2(r.width() * hot, 2.0));
    p.rect_filled(edge, 0.0, accent());
    let middle = line + foot / 2.0;
    let mut room = r.width() - 36.0;
    if let Some(page) = opens {
        let ink = mix(SOFT, TEXT, hot);
        let tip = pos2(r.right() - 18.0 + hot * 3.0, middle);
        p.add(egui::Shape::line(vec![tip + vec2(-5.0, -5.0), tip, tip + vec2(-5.0, 5.0)], Stroke::new(1.6, mix(SOFT, accent(), hot))));
        room -= text(p, pos2(r.right() - 34.0, middle), Align2::RIGHT_CENTER, page, font(12.5), ink).width() + 34.0;
    }
    short(p, pos2(r.left() + 18.0, middle - 11.0), Align2::LEFT_CENTER, name, bold(15.0), TEXT, room);
    short(p, pos2(r.left() + 18.0, middle + 11.0), Align2::LEFT_CENTER, state, font(12.0), MUTED, room);
    if response.has_focus() {
        p.rect_stroke(r.expand(2.0), 0.0, Stroke::new(1.5, TEXT), StrokeKind::Outside);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, opens.is_some(), name));
    let picture = Rect::from_min_max(r.min + vec2(14.0, 12.0), pos2(r.right() - 14.0, line - 8.0));
    let clicked = response.clicked();
    if opens.is_some() {
        response.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    (clicked, picture)
}

fn visual_icon(v: Visual) -> Icon {
    match v {
        Visual::Default => Icon::Display,
        Visual::Racing => Icon::Racing,
        Visual::Scenery => Icon::Mountain,
        Visual::Strategy => Icon::Shield,
        Visual::Shooter => Icon::Target,
        Visual::Cinema => Icon::Film,
        Visual::Eyecare => Icon::Eye,
        Visual::Vivid => Icon::Diamond,
        Visual::Reading => Icon::Book,
    }
}

/// Lets the user pick a program to add to the library.
fn pick_program() -> Option<Game> {
    let path = rfd::FileDialog::new().add_filter("Programs", &["exe"]).pick_file()?;
    let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    Some(Game { name, launch: path.to_string_lossy().into_owned(), path, ..Default::default() })
}

fn store(launch: &str) -> &'static str {
    if launch.starts_with("steam://") {
        "Steam"
    } else if launch.starts_with("com.epicgames") {
        "Epic Games"
    } else {
        "Program"
    }
}

/// Game pictures, read on another thread so that the window never waits for the disk.
#[derive(Default)]
pub struct Covers {
    asked: HashSet<String>,
    found: Arc<Mutex<Vec<(String, art::Picture)>>>,
    ready: HashMap<String, (egui::TextureHandle, bool)>,
}
impl Covers {
    fn load(&mut self, ctx: &egui::Context, games: &[Game]) {
        let new: Vec<Game> = games.iter().filter(|g| self.asked.insert(g.launch.clone())).cloned().collect();
        if !new.is_empty() {
            let (found, ctx) = (self.found.clone(), ctx.clone());
            std::thread::spawn(move || {
                for game in new {
                    if let Some(picture) = art::find(&game) {
                        found.lock().unwrap_or_else(|e| e.into_inner()).push((game.launch, picture));
                        ctx.request_repaint();
                    }
                }
            });
        }
        for (launch, p) in self.found.lock().unwrap_or_else(|e| e.into_inner()).drain(..) {
            let image = egui::ColorImage::from_rgba_unmultiplied(p.size, &p.rgba);
            let texture = ctx.load_texture(&launch, image, egui::TextureOptions::LINEAR);
            self.ready.insert(launch, (texture, p.is_cover));
        }
    }
    fn get(&self, launch: &str) -> Option<(&egui::TextureHandle, bool)> {
        self.ready.get(launch).map(|(t, cover)| (t, *cover))
    }
}

/// When each key or button was held, as (input, from, to) in milliseconds, and the length of the whole macro.
fn holds(steps: &[Step]) -> (Vec<(Input, u32, u32)>, u32) {
    let (mut out, mut open, mut now) = (vec![], Vec::<(Input, u32)>::new(), 0u32);
    for s in steps {
        now = now.saturating_add(s.wait_ms);
        if s.down {
            open.push((s.input, now));
        } else if let Some(i) = open.iter().position(|(input, _)| *input == s.input) {
            out.push((s.input, open.remove(i).1, now));
        }
    }
    out.extend(open.into_iter().map(|(input, from)| (input, from, now)));
    (out, now)
}

/// Draws a macro as one row for each key, with bars for the time it is held.
fn timeline(ui: &Ui, r: Rect, steps: &[Step], at: Option<f32>) {
    const ROWS: usize = 5;
    let (held, length) = holds(steps);
    let mut keys: Vec<Input> = vec![];
    for s in steps.iter().filter(|s| s.down) {
        if !keys.contains(&s.input) {
            keys.push(s.input);
        }
    }
    let p = ui.painter();
    p.rect(r, 0.0, WELL, Stroke::new(1.0, TRACK), StrokeKind::Inside);
    let plot = Rect::from_min_max(r.min + vec2(96.0, 8.0), r.max - vec2(14.0, 20.0));
    let x = |ms: f32| plot.left() + plot.width() * ms / length.max(1) as f32;
    for i in 0..=4 {
        let ms = length as f32 * i as f32 / 4.0;
        p.line_segment([pos2(x(ms), plot.top()), pos2(x(ms), plot.bottom())], Stroke::new(1.0, Color32::from_rgb(36, 36, 36)));
        if length > 0 {
            let side = if i == 4 { Align2::RIGHT_CENTER } else { Align2::CENTER_CENTER };
            text(p, pos2(x(ms) + if i == 4 { 8.0 } else { 0.0 }, plot.bottom() + 10.0), side, format!("{:.1} s", ms / 1000.0), font(10.5), MUTED);
        }
    }
    let tall = plot.height() / ROWS as f32;
    let shown = if keys.len() > ROWS { ROWS - 1 } else { keys.len() };
    for (i, key) in keys.iter().take(shown).enumerate() {
        let y = plot.top() + (i as f32 + 0.5) * tall;
        short(p, pos2(r.left() + 10.0, y), Align2::LEFT_CENTER, &key_name(*key), font(12.0), SOFT, 78.0);
        let color = mix(cool(), accent(), i as f32 / (shown.max(2) - 1) as f32);
        for (_, from, to) in held.iter().filter(|h| h.0 == *key) {
            let bar = Rect::from_min_max(pos2(x(*from as f32), y - tall * 0.32), pos2(x(*to as f32).max(x(*from as f32) + 3.0), y + tall * 0.32));
            let on = at.is_some_and(|at| (*from as f32..=*to as f32).contains(&at));
            p.rect_filled(bar, 1.5, if on { TEXT } else { color });
        }
    }
    if shown < keys.len() {
        let y = plot.bottom() - tall / 2.0;
        text(p, pos2(r.left() + 10.0, y), Align2::LEFT_CENTER, format!("and {} more", keys.len() - shown), font(12.0), MUTED);
    }
    if let Some(at) = at.filter(|at| *at <= length as f32) {
        p.line_segment([pos2(x(at), plot.top()), pos2(x(at), plot.bottom())], Stroke::new(2.0, TEXT));
    }
}

impl App {
    pub(super) fn devices(&mut self, ui: &mut Ui) {
        let (has_keyboard, others) = self.parts();
        section(ui, "This laptop");
        ui.add_space(6.0);
        let gap = 16.0;
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width().min(1120.0), 306.0), Sense::hover());
        let half = (area.width() - gap) / 2.0;
        let left = Rect::from_min_size(area.min, vec2(half, area.height()));
        let mode = self.snap.mode.and_then(|id| self.snap.config.profile(id)).map(|p| format!("{} mode", p.name));
        let gpu = self.snap.gpu_mode.map(|gpu| format!("{} graphics", gpu.name()));
        let state = match [mode, gpu].into_iter().flatten().collect::<Vec<_>>() {
            known if known.is_empty() => self.snap.cpu.name.clone(),
            known => known.join("  \u{b7}  "),
        };
        let (open, picture) = device_card(ui, left, &super::short_model(&self.snap.model), &state, Some("System Settings"));
        self.laptop_picture(ui, picture);
        if open {
            self.page = Page::System;
        }
        if has_keyboard {
            let lit = self.snap.lights != Lights::None;
            let light = self.snap.config.lighting;
            let state = match self.snap.lights {
                Lights::None => "No light that GMatrix can control".into(),
                _ if light.brightness == 0 || light.effect == Effect::Dark => "Light is off".into(),
                Lights::Level => format!("Backlight  \u{b7}  {}% brightness", light.brightness as u32 * 100 / 3),
                _ => format!("{}  \u{b7}  {}% brightness", light.effect.name(), light.brightness as u32 * 100 / 3),
            };
            let right = Rect::from_min_size(pos2(left.right() + gap, area.top()), left.size());
            let (open, picture) = device_card(ui, right, "Laptop keyboard", &state, lit.then_some("Lighting"));
            let (zones, level) = self.keyboard_light(ui.ctx());
            let width = (picture.width() - 24.0).min(picture.height() * 2.7);
            keyboard(ui.painter(), Rect::from_center_size(picture.center() + vec2(0.0, 6.0), vec2(width, width * 0.33 + 20.0)), &zones, level);
            if open {
                (self.page, self.tab) = (Page::System, Tab::Lighting);
            }
        }
        ui.add_space(20.0);
        section(ui, "Connected ASUS devices");
        ui.add_space(6.0);
        if others.is_empty() {
            let (r, _) = ui.allocate_exact_size(vec2(area.width(), 84.0), Sense::hover());
            let p = ui.painter();
            plate(p, r, CARD, Stroke::new(1.0, TRACK));
            for (i, icon) in [Icon::Mouse, Icon::Keyboard, Icon::Sound].into_iter().enumerate() {
                icons::draw(p, r.left_center() + vec2(36.0 + i as f32 * 42.0, 0.0), 26.0, icon, LINE);
            }
            text(p, r.left_center() + vec2(166.0, -10.0), Align2::LEFT_CENTER, "Nothing else is connected", bold(13.5), TEXT);
            text(p, r.left_center() + vec2(166.0, 11.0), Align2::LEFT_CENTER, "ASUS mice, keyboards and headsets show up here when you plug them in.", font(12.0), MUTED);
            return;
        }
        let per_row = ((area.width() + gap) / 280.0).floor().max(1.0) as usize;
        let wide = (area.width() - gap * (per_row - 1) as f32) / per_row as f32;
        for row in others.chunks(per_row) {
            let (line, _) = ui.allocate_exact_size(vec2(area.width(), 84.0), Sense::hover());
            for (i, part) in row.iter().enumerate() {
                let r = Rect::from_min_size(line.min + vec2(i as f32 * (wide + gap), 0.0), vec2(wide, 84.0));
                let sense = if part.gear.is_some() { Sense::click() } else { Sense::hover() };
                let response = ui.interact(r, ui.scope_id().with(("device", part.product, &part.gear)), sense);
                let hot = super::motion::heat(ui, &response);
                let p = ui.painter();
                let rim = if part.gear.is_some() { accent() } else { LINE };
                plate(p, r, CARD, Stroke::new(1.0, mix(TRACK, rim, hot)));
                icons::draw(p, r.left_center() + vec2(42.0, 0.0), 40.0, part.icon, mix(SOFT, TEXT, hot));
                short(p, r.left_center() + vec2(78.0, -10.0), Align2::LEFT_CENTER, &part.name, bold(13.5), TEXT, wide - 96.0);
                short(p, r.left_center() + vec2(78.0, 11.0), Align2::LEFT_CENTER, &part.state, font(12.0), MUTED, wide - 96.0);
                let Some(id) = &part.gear else {
                    response.on_hover_text(format!("USB device {:04X}. GMatrix only lists it.", part.product));
                    continue;
                };
                response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &part.name));
                if response.has_focus() {
                    ui.painter().rect_stroke(r.expand(2.0), 0.0, Stroke::new(1.5, TEXT), StrokeKind::Outside);
                }
                if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    self.open_gear(id);
                }
            }
            ui.add_space(gap - ui.spacing().item_spacing.y);
        }
    }
    pub(super) fn aura(&mut self, ui: &mut Ui) {
        tabs(ui, &[(0, "Sync devices"), (1, "Aura Effects")], &mut self.aura_tab, 147.0);
        if self.aura_tab == 1 {
            return self.lighting(ui);
        }
        ui.label("Click a device to set its lighting effect.");
        muted(ui, "Switch on a mouse, keyboard or headset to give it the light of this laptop.");
        ui.add_space(10.0);
        let lit: Vec<_> = self.snap.gear.iter().filter(|g| !g.lights.is_empty()).cloned().collect();
        let mut items = vec![];
        if self.snap.lights == Lights::None {
            muted(ui, "No keyboard light was found that GMatrix can control.");
        } else {
            items.push(Tile { icon: Icon::Keyboard, name: "Keyboard and light bar", about: "Set device lighting", on: true });
        }
        let own = items.len();
        items.extend(lit.iter().map(|g| {
            let on = self.is_synced(g);
            Tile { icon: super::gear::icon(g.kind), name: &g.name, about: if on { "Follows this laptop" } else { "Has its own light" }, on }
        }));
        let clicked = if items.is_empty() { None } else { tiles(ui, &items, false, 4) };
        match clicked {
            Some(i) if i < own => self.aura_tab = 1,
            Some(i) => self.send(Command::SyncGear(lit[i - own].id.clone(), !items[i].on)),
            None => {}
        }
        if !lit.is_empty() {
            ui.add_space(10.0);
            muted(ui, "Effects a device does not have are shown as the nearest one. Effects that follow music, heat or the screen become one color.");
        }
    }

    pub(super) fn scenarios(&mut self, ui: &mut Ui) {
        muted(ui, "Choose what changes while an app or game runs. Your settings come back when it closes.");
        ui.add_space(6.0);
        let games = self.snap.config.games.clone();
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 470.0), Sense::hover());
        let left = Rect::from_min_size(area.min, vec2(270.0, area.height()));
        ui.painter().rect(left, 0.0, WELL, Stroke::new(1.0, LINE), StrokeKind::Inside);
        within(ui, left.shrink(10.0), |ui| {
            if button(ui, "Add a program\u{2026}").clicked() {
                if let Some(game) = pick_program() {
                    self.scenario = Some(game.launch.clone());
                    self.send(Command::AddGame(game));
                }
            }
            ui.add_space(4.0);
            egui::ScrollArea::vertical().id_salt("scenario apps").auto_shrink(false).show(ui, |ui| {
                for game in &games {
                    let on = self.scenario.as_ref() == Some(&game.launch);
                    if self.list_item(ui, &game.name, on, game.has_profile()) {
                        self.scenario = Some(game.launch.clone());
                    }
                }
                if games.is_empty() {
                    muted(ui, "No apps yet. Add one, or find your games in Game Library.");
                }
            });
        });
        let chosen = games.iter().find(|g| Some(&g.launch) == self.scenario.as_ref()).or(games.first());
        let Some(game) = chosen.cloned() else { return };
        self.scenario = Some(game.launch.clone());
        let mut edit = game.clone();
        within(ui, Rect::from_min_max(pos2(left.right() + 24.0, area.top()), area.max), |ui| {
            section(ui, &format!("Configuration for {}", game.name));
            row(ui, "Operating mode", "", 190.0, |ui| self.mode_choice(ui, "scenario mode", &mut edit.mode));
            row(ui, "Refresh rate", "", 190.0, |ui| {
                let shown = edit.hz.map_or("Do not change".into(), |h| format!("{h} Hz"));
                ComboBox::from_id_salt("scenario hz").width(170.0).selected_text(shown).show_ui(ui, |ui| {
                    ui.selectable_value(&mut edit.hz, None, "Do not change");
                    for &hz in self.snap.panel.iter().flat_map(|p| &p.rates) {
                        ui.selectable_value(&mut edit.hz, Some(hz), format!("{hz} Hz"));
                    }
                });
            });
            row(ui, "GameVisual", "", 190.0, |ui| {
                ComboBox::from_id_salt("scenario visual").width(170.0).selected_text(edit.visual.map_or("Do not change", Visual::name)).show_ui(ui, |ui| {
                    ui.selectable_value(&mut edit.visual, None, "Do not change");
                    for v in Visual::ALL {
                        ui.selectable_value(&mut edit.visual, Some(v), v.name());
                    }
                });
            });
            row(ui, "Keyboard lighting", "", 190.0, |ui| {
                ComboBox::from_id_salt("scenario light").width(170.0).selected_text(edit.effect.map_or("Do not change", Effect::name)).show_ui(ui, |ui| {
                    ui.selectable_value(&mut edit.effect, None, "Do not change");
                    for e in self.snap.lights.effects() {
                        ui.selectable_value(&mut edit.effect, Some(e), e.name());
                    }
                });
            });
            if toggle_row(ui, "Turn off the Windows key", "", edit.lock_windows_key) {
                edit.lock_windows_key = !edit.lock_windows_key;
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if button(ui, "Reset to default").clicked() {
                    edit = Game { name: game.name.clone(), launch: game.launch.clone(), path: game.path.clone(), ..Default::default() };
                }
                if button(ui, "Remove from list").clicked() {
                    self.send(Command::RemoveGame(game.launch.clone()));
                    self.scenario = None;
                }
            });
        });
        if edit != game {
            self.send(Command::UpdateGame(edit));
        }
    }

    fn list_item(&self, ui: &mut Ui, name: &str, on: bool, marked: bool) -> bool {
        let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 32.0), Sense::click());
        let hot = super::motion::heat(ui, &response);
        let p = ui.painter();
        if on {
            across(p, r, tone(112, 22, 30), WELL);
            p.rect_filled(Rect::from_min_size(r.min, vec2(3.0, r.height())), 0.0, accent());
        } else if hot > 0.0 {
            across(p, r, mix(WELL, Color32::from_rgb(54, 54, 54), hot), WELL);
        }
        short(p, r.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, name, font(13.0), TEXT, r.width() - 40.0);
        if marked {
            icons::draw(p, r.right_center() - vec2(14.0, 0.0), 13.0, Icon::Check, accent());
        }
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name));
        response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
    }

    pub(super) fn macros(&mut self, ui: &mut Ui) {
        let macros = self.snap.config.macros.clone();
        if let Some(steps) = self.snap.recording.clone() {
            return self.recorder(ui, &steps, macros.len());
        }
        self.recording_since = None;
        ui.horizontal(|ui| {
            if icon_button(ui, Icon::Record, "Record new macro", true).clicked() {
                self.recording_since = Some(Instant::now());
                self.send(Command::StartRecording);
            }
            if icon_button(ui, Icon::Key, "Assign to a key", false).clicked() {
                (self.page, self.tab) = (Page::System, Tab::Keys);
            }
        });
        muted(ui, "Everything you type or click is recorded until you stop, so do not type passwords. Many online games ban macros.");
        ui.add_space(8.0);
        if macros.is_empty() {
            empty_page(ui, Icon::Macro, "No macros yet", "A macro plays a series of keys and clicks for you.");
            ui.add_space(12.0);
            let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 116.0), Sense::hover());
            let width = (area.width() - 40.0) / 3.0;
            let guide = [
                (Icon::Record, "1. Record", "Press Record new macro, then type or click what you want repeated."),
                (Icon::Stop, "2. Stop and save", "Come back here and stop. You can rename it and change the timing."),
                (Icon::Key, "3. Assign to a key", "Choose which ROG or Fn key plays the macro."),
            ];
            for (i, (icon, title, about)) in guide.into_iter().enumerate() {
                let r = Rect::from_min_size(area.min + vec2(i as f32 * (width + 20.0), 0.0), vec2(width, area.height()));
                let p = ui.painter();
                plate(p, r, CARD, Stroke::NONE);
                p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, LINE));
                icons::draw(p, r.min + vec2(28.0, 30.0), 24.0, icon, accent());
                text(p, r.min + vec2(52.0, 30.0), Align2::LEFT_CENTER, title, bold(13.5), TEXT);
                let words = p.layout(about.into(), font(12.5), MUTED, width - 36.0);
                p.galley(r.min + vec2(18.0, 54.0), words, MUTED);
            }
            return;
        }
        self.macro_open = self.macro_open.min(macros.len() - 1);
        let open = self.macro_open;
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 480.0), Sense::hover());
        let left = Rect::from_min_size(area.min, vec2(220.0, area.height()));
        panel(ui.painter(), left);
        within(ui, left.shrink(10.0), |ui| {
            egui::ScrollArea::vertical().id_salt("macro list").auto_shrink(false).show(ui, |ui| {
                for (i, m) in macros.iter().enumerate() {
                    if self.list_item(ui, &m.name, i == open, false) {
                        self.macro_open = i;
                    }
                }
            });
        });
        let mut edit = macros[open].clone();
        let side = Rect::from_min_max(pos2(left.right() + 24.0, area.top()), area.max);
        within(ui, side, |ui| {
            ui.horizontal(|ui| {
                ui.label("Name");
                let mut name = self.macro_name.as_ref().filter(|(i, _)| *i == open).map_or(edit.name.clone(), |(_, n)| n.clone());
                let response = ui.add(TextEdit::singleline(&mut name).desired_width(180.0).char_limit(30));
                if response.lost_focus() {
                    edit.name = name.trim().into();
                    self.macro_name = None;
                } else if response.changed() {
                    self.macro_name = Some((open, name));
                }
                if icon_button(ui, Icon::Play, "Play in 3 seconds", false).clicked() {
                    if !self.snap.read_only {
                        self.trying = Some((open, Instant::now()));
                    }
                    let service = self.service.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_secs(3));
                        service.send(Command::PlayMacro(open));
                    });
                }
                if icon_button(ui, Icon::Trash, "Remove", false).clicked() {
                    self.question = Some(Question::RemoveMacro(open));
                }
            });
            let (_, length) = holds(&edit.steps);
            // Shows the countdown and then where the macro is. It goes on while another app is in front.
            let at = self.trying.filter(|(i, _)| *i == open).map(|(_, since)| since.elapsed().as_secs_f32() * 1000.0 - 3000.0);
            if at.is_some_and(|at| at > length as f32 + 300.0) {
                self.trying = None;
            } else if at.is_some() {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
            }
            let presses = edit.steps.iter().filter(|s| s.down).count();
            let about = match at {
                Some(at) if at < 0.0 => format!("Starts in {:.0}. Switch to the app where it should play.", (-at / 1000.0).ceil()),
                Some(_) => "Playing".into(),
                None => format!("{presses} {}, {:.1} seconds", if presses == 1 { "press" } else { "presses" }, length as f32 / 1000.0),
            };
            let top = side.top() + 38.0;
            text(ui.painter(), pos2(side.left(), top + 8.0), Align2::LEFT_CENTER, about, font(12.5), if at.is_some() { accent() } else { MUTED });
            let chart = Rect::from_min_size(pos2(side.left(), top + 22.0), vec2(side.width() - 12.0, 128.0));
            timeline(ui, chart, &edit.steps, at.filter(|at| *at >= 0.0));

            let table = Rect::from_min_max(pos2(side.left(), chart.bottom() + 12.0), side.max);
            let p = ui.painter();
            for (x, name) in [(8.0, "#"), (50.0, "Wait before"), (190.0, "Key or click"), (330.0, "Action")] {
                text(p, table.min + vec2(x, 8.0), Align2::LEFT_CENTER, name, font(12.0), MUTED);
            }
            let mut remove = None;
            within(ui, table.with_min_y(table.top() + 20.0), |ui| {
                egui::ScrollArea::vertical().id_salt(("steps", open)).auto_shrink(false).show(ui, |ui| {
                    for (i, step) in edit.steps.iter_mut().enumerate() {
                        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width() - 12.0, 36.0), Sense::hover());
                        let hot = super::motion::ease(ui.ctx(), ui.scope_id().with(("step", i)), ui.rect_contains_pointer(r));
                        let p = ui.painter();
                        across(p, r, mix(BACK, Color32::from_rgb(38, 38, 38), hot).gamma_multiply(hot), Color32::TRANSPARENT);
                        p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, TRACK));
                        text(p, r.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, i + 1, font(12.0), MUTED);
                        key_cap(p, Rect::from_min_size(pos2(r.left() + 190.0, r.top() + 5.0), vec2(110.0, 24.0)), &key_name(step.input), step.down);
                        let (icon, word, ink) = if step.down { (Icon::Down, "Press", accent()) } else { (Icon::Up, "Release", MUTED) };
                        icons::draw(p, pos2(r.left() + 338.0, r.center().y), 14.0, icon, ink);
                        text(p, pos2(r.left() + 353.0, r.center().y), Align2::LEFT_CENTER, word, font(12.5), SOFT);
                        let wait = Rect::from_min_size(pos2(r.left() + 50.0, r.top() + 5.0), vec2(110.0, 26.0));
                        ui.put(wait, DragValue::new(&mut step.wait_ms).range(0..=10_000).suffix(" ms"));
                        if picture_button(ui, Rect::from_min_size(pos2(r.right() - 32.0, r.top() + 4.0), vec2(28.0, 28.0)), Icon::Trash, "Delete").clicked() {
                            remove = Some(i);
                        }
                    }
                });
            });
            if let Some(i) = remove {
                remove_pair(&mut edit.steps, i);
            }
        });
        if edit != macros[open] {
            self.send(Command::SaveMacro(open, edit));
        }
    }

    /// The page while a macro is being recorded.
    fn recorder(&mut self, ui: &mut Ui, steps: &[Step], count: usize) {
        let since = self.recording_since.get_or_insert_with(Instant::now).elapsed().as_secs_f32();
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(66));
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 330.0), Sense::hover());
        let p = ui.painter();
        panel(p, r);
        let pulse = 0.5 + 0.5 * (since * 4.0).sin();
        let dot = r.min + vec2(38.0, 40.0);
        p.circle_filled(dot, 13.0 + pulse * 6.0, RED.gamma_multiply(0.25 * (1.0 - pulse)));
        p.circle_filled(dot, 9.0, RED);
        text(p, dot + vec2(30.0, -9.0), Align2::LEFT_CENTER, "Recording", bold(17.0), TEXT);
        let presses = steps.iter().filter(|s| s.down).count();
        text(p, dot + vec2(30.0, 12.0), Align2::LEFT_CENTER, format!("{since:.0} seconds, {presses} of up to {} presses", MAX_STEPS / 2), font(12.5), MUTED);
        // The newest keys are at the right.
        let y = r.top() + 84.0;
        let fit = ((r.width() - 40.0) / 92.0) as usize;
        let last: Vec<&Step> = steps.iter().filter(|s| s.down).collect();
        for (i, step) in last[last.len().saturating_sub(fit)..].iter().enumerate() {
            let held = steps.iter().rev().find(|s| s.input == step.input).is_some_and(|s| s.down);
            key_cap(p, Rect::from_min_size(pos2(r.left() + 20.0 + i as f32 * 92.0, y), vec2(84.0, 28.0)), &key_name(step.input), held);
        }
        if last.is_empty() {
            text(p, pos2(r.left() + 20.0, y + 14.0), Align2::LEFT_CENTER, "Type or click in any app. It is recorded there too.", font(13.0), SOFT);
        }
        timeline(ui, Rect::from_min_max(pos2(r.left() + 20.0, r.top() + 130.0), pos2(r.right() - 20.0, r.top() + 268.0)), steps, None);
        within(ui, Rect::from_min_size(pos2(r.left() + 20.0, r.top() + 286.0), vec2(300.0, 30.0)), |ui| {
            if icon_button(ui, Icon::Stop, "Stop and save", true).clicked() {
                self.send(Command::StopRecording);
                self.macro_open = count;
            }
        });
        muted(ui, "Do not type passwords while recording.");
    }

    pub(super) fn library(&mut self, ui: &mut Ui) {
        let total = self.snap.config.games.len();
        ui.horizontal(|ui| {
            if icon_button(ui, Icon::Sync, "Find Steam and Epic games", total == 0).clicked() {
                self.send(Command::ScanGames);
            }
            if icon_button(ui, Icon::Plus, "Add a program\u{2026}", false).clicked() {
                if let Some(game) = pick_program() {
                    self.send(Command::AddGame(game));
                }
            }
            let search = TextEdit::singleline(&mut self.search).hint_text("Search").desired_width(200.0);
            let r = ui.add(search.margin(egui::Margin { left: 30, right: 8, top: 4, bottom: 4 })).rect;
            icons::draw(ui.painter(), r.left_center() + vec2(16.0, 0.0), 14.0, Icon::Search, MUTED);
            muted(ui, format!("{total} {}", if total == 1 { "game" } else { "games" }));
        });
        ui.add_space(10.0);
        let wanted = self.search.to_lowercase();
        let mut games: Vec<Game> = self.snap.config.games.iter().filter(|g| g.name.to_lowercase().contains(&wanted)).cloned().collect();
        games.sort_by_key(|g| g.name.to_lowercase());
        if games.is_empty() {
            return if self.search.is_empty() {
                empty_page(ui, Icon::Library, "No games yet", "Find your installed games, or add any program yourself.")
            } else {
                empty_page(ui, Icon::Search, "No game has that name", "Check the spelling, or clear the search.")
            };
        }
        self.covers.load(ui.ctx(), &games);
        let (card, gap) = (vec2(178.0, 342.0), 16.0);
        let per_row = ((ui.available_width() + gap) / (card.x + gap)).floor().max(1.0) as usize;
        let rows = games.len().div_ceil(per_row) as f32;
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), rows * (card.y + gap)), Sense::hover());
        for (i, game) in games.into_iter().enumerate() {
            let place = vec2((i % per_row) as f32, (i / per_row) as f32) * (card + vec2(gap, gap));
            let r = Rect::from_min_size(area.min + place, card);
            if ui.is_rect_visible(r) {
                self.game_card(ui, r, game);
            }
        }
    }

    fn game_card(&mut self, ui: &mut Ui, r: Rect, game: Game) {
        let hot = super::motion::ease(ui.ctx(), ui.scope_id().with(("card", &game.launch)), ui.rect_contains_pointer(r));
        let running = self.snap.running_game.as_ref() == Some(&game.name);
        let p = ui.painter();
        plate(p, r, mix(CARD, Color32::from_rgb(40, 40, 40), hot), Stroke::NONE);
        let cover = r.with_max_y(r.bottom() - 84.0);
        match self.covers.get(&game.launch) {
            Some((picture, true)) => cut_picture(p, cover, picture, 1.0 + hot * 0.06, Color32::WHITE),
            other => {
                cut_fill(p, cover, tone(58, 18, 23), tone(22, 18, 19));
                if let Some((icon, _)) = other {
                    let size = 88.0 * (1.0 + hot * 0.06);
                    let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                    p.image(icon.id(), Rect::from_center_size(cover.center(), vec2(size, size)), whole, Color32::WHITE);
                } else {
                    let initial: String = game.name.chars().take(1).flat_map(char::to_uppercase).collect();
                    text(p, cover.center(), Align2::CENTER_CENTER, initial, wide(56.0), accent());
                }
            }
        }
        // Labels stay readable on any picture.
        down(p, cover.with_min_y(cover.bottom() - 60.0), Color32::TRANSPARENT, Color32::from_black_alpha(210));
        text(p, cover.left_bottom() + vec2(10.0, -13.0), Align2::LEFT_CENTER, store(&game.launch), font(11.5), SOFT);
        if game.has_profile() {
            icons::draw(p, cover.right_bottom() + vec2(-16.0, -14.0), 15.0, Icon::Profiles, accent());
        }
        if running {
            let tag = Rect::from_min_size(cover.min + vec2(0.0, 12.0), vec2(74.0, 20.0));
            p.rect_filled(tag, 0.0, accent());
            text(p, tag.center(), Align2::CENTER_CENTER, "Running", bold(12.0), on_accent());
        }
        short(p, pos2(r.left() + 12.0, cover.bottom() + 20.0), Align2::LEFT_CENTER, &game.name, bold(13.0), TEXT, r.width() - 24.0);
        p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, LINE));
        if hot > 0.0 {
            let half = vec2(r.width() / 2.0 * hot, 0.0);
            p.line_segment([r.center_bottom() - half, r.center_bottom() + half], Stroke::new(2.5, accent()));
        }
        let button = |x: f32| Rect::from_min_size(pos2(x, r.bottom() - 42.0), vec2(73.0, 28.0));
        if main_button_at(ui, button(r.left() + 12.0), "Play").clicked() {
            self.send(Command::Launch(game.launch.clone()));
        }
        if button_at(ui, button(r.right() - 85.0), "Profile").clicked() {
            self.scenario = Some(game.launch);
            self.page = Page::Scenario;
        }
    }

    pub(super) fn display(&mut self, ui: &mut Ui) {
        tabs(ui, &[(0, "GameVisual"), (1, "Screen")], &mut self.display_tab, 170.0);
        if self.display_tab == 0 {
            let now = self.snap.config.visual;
            let items: Vec<Tile> = Visual::ALL.iter().map(|v| Tile { icon: visual_icon(*v), name: v.name(), about: v.about(), on: *v == now }).collect();
            if let Some(i) = tiles(ui, &items, true, 4) {
                self.send(Command::SetVisual(Visual::ALL[i]));
            }
            ui.add_space(8.0);
            muted(ui, "These are GMatrix's own color filters, not ASUS's color profiles. They end when GMatrix closes.");
            return;
        }
        let Some(panel) = self.snap.panel.clone() else {
            muted(ui, "The built-in screen is off.");
            return;
        };
        section(ui, &format!("{} \u{d7} {}, connected to {}", panel.width, panel.height, panel.adapter));
        let mut hz = panel.hz;
        row(ui, "Refresh rate", "", 190.0, |ui| {
            ComboBox::from_id_salt("hz").width(170.0).selected_text(format!("{hz} Hz")).show_ui(ui, |ui| {
                for &rate in &panel.rates {
                    ui.selectable_value(&mut hz, rate, format!("{rate} Hz"));
                }
            });
        });
        if hz != panel.hz {
            self.send(Command::SetRefreshRate(hz));
        }
        let saver = self.snap.config.panel_saver;
        if toggle_row(ui, "Panel Power Saver", "60 Hz on battery, and the highest refresh rate when plugged in.", saver) {
            self.send(Command::SetPanelSaver(!saver));
        }
        if let Some(on) = self.snap.overdrive {
            if toggle_row(ui, "Panel Overdrive", "Sharpens fast motion. Turn it off if you see bright trails.", on) {
                self.send(Command::SetOverdrive(!on));
            }
        }
        if let Some(percent) = self.snap.screen_brightness {
            ui.add_space(10.0);
            framed(ui, |ui| {
                let mut v = percent as i32;
                if slider(ui, "Brightness", &mut v, 0..=100, 1, |v| format!("{v}%")).changed() {
                    self.send(Command::SetScreenBrightness(v as u8));
                }
            });
        }
    }

    pub(super) fn features(&mut self, ui: &mut Ui) {
        section(ui, "Tools");
        let mut go = |ui: &mut Ui, name: &str, about: &str, page: Page, tab: Tab| {
            if row(ui, name, about, 140.0, |ui| button(ui, "Open").clicked()) {
                self.page = page;
                self.tab = tab;
            }
        };
        go(ui, "Overlay", "Live readings on top of games: what it shows, its size, colors and shortcuts.", Page::Overlay, Tab::Configuration);
        go(ui, "Free up memory", "Return unused memory and stop apps.", Page::System, Tab::Memory);
        go(ui, "Key Assignment", "Give the ROG key and Fn keys another job.", Page::System, Tab::Keys);
        go(ui, "Resource Monitor", "Charts of the last five minutes, and recording to a file.", Page::System, Tab::Monitor);
        go(ui, "Other settings", "Graphics memory, sleep, NVIDIA's services and more.", Page::System, Tab::Other);
        ui.add_space(12.0);
        self.asus_services(ui);
    }

    pub(super) fn asus_services(&mut self, ui: &mut Ui) {
        section(ui, "ASUS services");
        let running: Vec<&str> = self.snap.services.iter().filter(|(_, on)| *on).map(|(n, _)| *n).collect();
        let stopped = self.snap.config.stopped_services.len();
        let about = format!("{} of {} are running. They use memory in the background, and Armoury Crate needs them.", running.len(), self.snap.services.len());
        let (mut stop, mut start) = (false, false);
        let any = !running.is_empty();
        row(ui, "ASUS background services", &about, 250.0, |ui| {
            stop = ui.add_enabled_ui(any, |ui| button(ui, "Stop")).inner.clicked();
            start = ui.add_enabled_ui(stopped > 0, |ui| button(ui, "Start again")).inner.clicked();
        });
        if any {
            muted(ui, running.join(", "));
        }
        if stop {
            self.question = Some(Question::StopServices);
        }
        if start {
            self.send(Command::StartAsusServices);
        }
    }

    fn theme_color(&mut self, ui: &mut Ui) {
        section(ui, "Theme color");
        let before = self.accent.map_or(self.snap.config.accent, |a| a.0);
        let mut color = before;
        row(ui, "Color of the window", "For marks, buttons and charts. The keyboard keeps its own color.", 350.0, |ui| {
            // Drawn from the right, so the list runs backwards.
            ui.spacing_mut().interact_size = vec2(44.0, 24.0);
            ui.color_edit_button_srgb(&mut color).on_hover_text("Choose your own color");
            ui.label("Own");
            ui.add_space(6.0);
            for (name, one) in ACCENTS.iter().rev() {
                let [r, g, b] = *one;
                if swatch(ui, name, Color32::from_rgb(r, g, b), before == *one) {
                    color = *one;
                }
            }
        });
        // Shown at once, and saved when the mouse is released.
        if color != before {
            self.accent = Some((color, None));
        }
        if let Some((color, sent @ None)) = &mut self.accent {
            if !ui.input(|i| i.pointer.any_down()) {
                *sent = Some(Instant::now());
                let command = Command::SetAccent(*color);
                self.send(command);
            }
        }
    }

    pub(super) fn settings(&mut self, ui: &mut Ui) {
        tabs(ui, &[(0, "General"), (1, "Update Center"), (2, "About")], &mut self.settings_tab, 170.0);
        let c = &self.snap.config;
        match self.settings_tab {
            0 => {
                let items = [
                    ("Start with Windows", "Opens in the tray, next to the clock.", self.snap.starts_with_windows, Command::SetStartWithWindows(!self.snap.starts_with_windows)),
                    ("Apply my last settings on start", "Sets the operating mode, charge limit, lighting and GameVisual again.", c.restore_on_start, Command::SetRestoreOnStart(!c.restore_on_start)),
                    ("Keep running when closed", "Scenario profiles and automatic switching need GMatrix to stay open.", c.close_to_tray, Command::SetCloseToTray(!c.close_to_tray)),
                    ("Use the laptop's special keys", "The ROG key, Fn keys and keyboard light keys work through GMatrix.", c.special_keys, Command::SetSpecialKeys(!c.special_keys)),
                    ("Look for new versions", "Asks GitHub once a day. GMatrix asks you before it downloads anything.", c.check_updates, Command::SetCheckUpdates(!c.check_updates)),
                ];
                for (name, about, on, command) in items {
                    if toggle_row(ui, name, about, on) {
                        self.send(command);
                    }
                }
                ui.add_space(12.0);
                self.theme_color(ui);
            }
            1 => self.update_center(ui),
            _ => {
                self.version_row(ui);
                row(ui, "Settings file", &Config::path().display().to_string(), 10.0, |_| {});
                let about = "Saves what this laptop supports to a text file, to help fix a feature that does not work. It has no serial number.";
                if row(ui, "Compatibility report", about, 140.0, |ui| button(ui, "Save\u{2026}").clicked()) {
                    let picked = rfd::FileDialog::new().set_file_name("GMatrix report.txt").add_filter("Text", &["txt"]).save_file();
                    if let Some(path) = picked {
                        self.send(Command::SaveReport(path));
                    }
                }
                muted(ui, "An independent app, not made or supported by ASUS. Free software under the GPL-3.0 licence: github.com/S4bbir/GMatrix");
            }
        }
    }
}

/// Deletes a step and the press or release that belongs to it, so no key is left held.
fn remove_pair(steps: &mut Vec<gmatrix::input::Step>, i: usize) {
    let (input, down): (Input, bool) = (steps[i].input, steps[i].down);
    let other = if down {
        steps.iter().enumerate().skip(i + 1).find(|(_, s)| s.input == input && !s.down).map(|(n, _)| n)
    } else {
        steps[..i].iter().rposition(|s| s.input == input && s.down)
    };
    let mut gone = vec![i];
    gone.extend(other);
    gone.sort_unstable();
    for n in gone.into_iter().rev() {
        steps.remove(n);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gmatrix::input::Step;

    #[test]
    fn overlapping_keys_get_their_own_bars() {
        let step = |k, down, wait_ms| Step { wait_ms, input: Input::Key(k), down };
        let steps = [step(65, true, 0), step(66, true, 100), step(65, false, 50), step(67, true, 10), step(66, false, 40)];
        let (held, length) = holds(&steps);
        // The last key is never released, so its bar ends with the macro.
        assert_eq!(held, [(Input::Key(65), 0, 150), (Input::Key(66), 100, 200), (Input::Key(67), 160, 200)]);
        assert_eq!(length, 200);
        assert_eq!(holds(&[]), (vec![], 0));
    }

    #[test]
    fn deleting_a_press_deletes_its_release() {
        let step = |k, down| Step { wait_ms: 1, input: Input::Key(k), down };
        let all = vec![step(65, true), step(66, true), step(65, false), step(66, false)];
        for i in [0, 2] {
            let mut s = all.clone();
            remove_pair(&mut s, i);
            assert_eq!(s, [step(66, true), step(66, false)]);
        }
    }
}
