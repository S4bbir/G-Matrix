//! The settings of connected mice, keyboards and headsets.
use super::{App, Page, device::effect_icon, icons::{self, Icon}, motion, theme::*, widgets::*};
use eframe::egui::{self, Align2, Color32, ComboBox, DragValue, Rect, Sense, Stroke, Ui, vec2};
use gmatrix::{
    aura::Speed,
    gear::{Form, Gear, Glow, Group, Kind, Light, Setting, What, pack, unpack},
    service::Command,
};
use std::time::Instant;

pub fn icon(kind: Kind) -> Icon {
    match kind {
        Kind::Mouse => Icon::Mouse,
        Kind::Keyboard => Icon::Keyboard,
        Kind::Headset => Icon::Sound,
        Kind::Mat => Icon::Aura,
    }
}

/// One entry among the connected devices.
pub struct Part {
    pub product: u16,
    pub icon: Icon,
    pub name: String,
    pub state: String,
    /// Its id, if GMatrix can control it.
    pub gear: Option<String>,
}
impl Part {
    pub fn known(gear: &Gear) -> Self {
        Self { product: gear.product, icon: icon(gear.kind), name: gear.name.clone(), state: state(gear), gear: Some(gear.id.clone()) }
    }
    pub fn listed(product: u16, name: &str) -> Self {
        let name = super::pages::device_name(name);
        Self { product, icon: super::pages::device_icon(&name), name, state: "Connected".into(), gear: None }
    }
}

fn state(gear: &Gear) -> String {
    match gear.charge {
        _ if !gear.ready => "Asleep or turned off".into(),
        Some(c) => {
            let charging = if c.charging { "  \u{b7}  Charging" } else { "" };
            match c.parts {
                Some([left, right, case]) => format!("Left {left}%  \u{b7}  Right {right}%  \u{b7}  Case {case}%{charging}"),
                None => format!("Battery {}%{charging}", c.percent),
            }
        }
        None => "Connected".into(),
    }
}

/// What is being changed on the page.
#[derive(Default)]
pub struct Shown {
    id: Option<String>,
    /// The part whose light is shown; `None` is all of them.
    zone: Option<usize>,
    /// Values held until the device has them, and when they were sent.
    value: Option<(What, i32, Option<Instant>)>,
    light: Option<(Light, Option<Instant>)>,
}

/// Whether an edit can be dropped: it arrived, or it took too long.
fn settled(sent: Option<Instant>, same: bool) -> bool {
    sent.is_some_and(|t| same || t.elapsed().as_secs() >= 2)
}

impl App {
    pub(super) fn open_gear(&mut self, id: &str) {
        self.gear = Shown { id: Some(id.into()), ..Default::default() };
        self.page = Page::Gear;
    }
    pub(super) fn is_synced(&self, gear: &Gear) -> bool {
        self.snap.config.gear.get(&gear.model).is_some_and(|s| s.synced)
    }

    pub(super) fn gear_page(&mut self, ui: &mut Ui) {
        let chosen = self.snap.gear.iter().find(|g| Some(&g.id) == self.gear.id.as_ref());
        let chosen = if self.gear.id.is_none() { self.snap.gear.first() } else { chosen };
        let Some(gear) = chosen.cloned() else {
            return empty_page(ui, Icon::Mouse, "This device is not connected", "Plug it in, or wake it up, and it shows up here again.");
        };
        self.gear.id = Some(gear.id.clone());
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 92.0), Sense::hover());
        let p = ui.painter();
        plate(p, r, CARD, Stroke::new(1.0, TRACK));
        icons::draw(p, r.left_center() + vec2(52.0, 0.0), 54.0, icon(gear.kind), TEXT);
        short(p, r.left_center() + vec2(98.0, -11.0), Align2::LEFT_CENTER, &gear.name, bold(16.0), TEXT, r.width() - 300.0);
        text(p, r.left_center() + vec2(98.0, 13.0), Align2::LEFT_CENTER, state(&gear), font(12.5), SOFT);
        if let Some(c) = gear.charge {
            let place = Rect::from_center_size(r.right_center() - vec2(84.0, 0.0), vec2(104.0, 40.0));
            battery(p, place, c.percent as f32 / 100.0, None, None);
        }
        ui.add_space(16.0);
        if !gear.ready {
            muted(ui, "It does not answer. Move the mouse, press a key or turn the device on, and its settings show up here.");
            return;
        }
        if !gear.lights.is_empty() {
            self.gear_light(ui, &gear);
            ui.add_space(14.0);
        }
        for (group, name) in Group::ALL {
            let settings: Vec<&Setting> = gear.settings.iter().filter(|s| s.what.group() == group).collect();
            if settings.is_empty() {
                continue;
            }
            section(ui, name);
            ui.add_space(6.0);
            for s in &settings {
                self.gear_setting(ui, &gear, s);
            }
            ui.add_space(14.0);
        }
        if let Some((what, value, sent @ None)) = &mut self.gear.value
            && !ui.input(|i| i.pointer.any_down())
        {
            *sent = Some(Instant::now());
            let command = Command::SetGear(gear.id.clone(), *what, *value);
            self.send(command);
        }
    }

    fn gear_setting(&mut self, ui: &mut Ui, gear: &Gear, s: &Setting) {
        let what = s.what;
        // The color of a stage is next to its DPI.
        if matches!(what, What::StageColor(_)) {
            return;
        }
        if self.gear.value.is_some_and(|(w, v, sent)| w == what && settled(sent, v == s.value)) {
            self.gear.value = None;
        }
        let held = |shown: &Self, what: What, now: i32| shown.gear.value.filter(|v| v.0 == what).map_or(now, |v| v.1);
        let mut value = held(self, what, s.value);
        let before = value;
        let (name, about) = (what.name(), what.about());
        match &s.form {
            Form::Switch => {
                if toggle_row(ui, &name, about, value != 0) {
                    value = (value == 0) as i32;
                }
            }
            Form::Choice(items) => {
                row(ui, &name, about, 200.0, |ui| {
                    let now = items.iter().find(|(v, _)| *v == value).map_or("", |(_, n)| n);
                    ComboBox::from_id_salt("choice").width(180.0).selected_text(now).show_ui(ui, |ui| {
                        for (v, n) in items {
                            ui.selectable_value(&mut value, *v, n);
                        }
                    });
                });
            }
            Form::Range { min, max, step, unit } => {
                let stage = match what {
                    What::Dpi(i) => Some(What::StageColor(i)),
                    _ => None,
                };
                let color = stage.and_then(|c| gear.get(c).map(|now| (c, now)));
                let edited = row(ui, &name, about, 430.0, |ui| {
                    ui.spacing_mut().interact_size = vec2(92.0, 26.0);
                    let number = DragValue::new(&mut value).range(*min..=*max).speed(*step as f32 / 4.0).suffix(*unit).update_while_editing(false);
                    ui.add(number);
                    let mut edited = None;
                    if let Some((what, now)) = color {
                        ui.spacing_mut().interact_size = vec2(26.0, 26.0);
                        let now = held(self, what, now);
                        let mut rgb = unpack(now);
                        ui.color_edit_button_srgb(&mut rgb);
                        edited = (pack(rgb) != now).then_some((what, pack(rgb)));
                    }
                    ui.add_space(8.0);
                    ui.allocate_ui(vec2(ui.available_width(), 24.0), |ui| {
                        if stage.is_none() && what != What::ZoneDpi {
                            let mut at = (value - min) / step;
                            if bare_slider(ui, &name, &mut at, 0..=(max - min) / step).changed() {
                                value = min + at * step;
                            }
                            return;
                        }
                        // Most people stay below 3200 DPI, so low values get more room.
                        let all = (max - min) as f32;
                        let mut at = (((value - min) as f32 / all).sqrt() * 200.0).round() as i32;
                        if bare_slider(ui, &name, &mut at, 0..=200).changed() {
                            value = min + ((at as f32 / 200.0).powi(2) * all) as i32;
                        }
                    });
                    edited
                });
                value = s.form.fit(value).unwrap_or(value);
                if let Some((what, color)) = edited {
                    self.gear.value = Some((what, color, None));
                }
                if let Some((c, now)) = color && self.gear.value.is_some_and(|(w, v, sent)| w == c && settled(sent, v == now)) {
                    self.gear.value = None;
                }
            }
            Form::Color => {}
        }
        if value != before {
            self.gear.value = Some((what, value, None));
        }
    }

    fn gear_light(&mut self, ui: &mut Ui, gear: &Gear) {
        section(ui, "Lighting");
        ui.add_space(6.0);
        let synced = self.is_synced(gear);
        if toggle_row(ui, "Follow this laptop", "Uses the light effect and colors of the laptop's keyboard", synced) {
            self.send(Command::SyncGear(gear.id.clone(), !synced));
        }
        if synced {
            ui.add_space(6.0);
            return muted(ui, "Effects this device does not have are shown as the nearest one.");
        }
        ui.add_space(8.0);
        if gear.zones.len() > 1 {
            let mut zones = vec![(None, "All")];
            zones.extend(gear.zones.iter().enumerate().map(|(i, z)| (Some(i), *z)));
            let before = self.gear.zone;
            tabs(ui, &zones, &mut self.gear.zone, 140.0);
            if self.gear.zone != before {
                self.gear.light = None;
            }
            ui.add_space(4.0);
        } else {
            self.gear.zone = None;
        }
        let zone = self.gear.zone.filter(|z| *z < gear.lights.len());
        let real = gear.lights[zone.unwrap_or(0)];
        if self.gear.light.is_some_and(|(l, sent)| settled(sent, l == real)) {
            self.gear.light = None;
        }
        let mut light = self.gear.light.map_or(real, |l| l.0);
        let before = light;
        let glows = gear.glows(zone);
        let cell = vec2(96.0, 88.0);
        let per_row = ((ui.available_width() / cell.x) as usize).max(1);
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), glows.len().div_ceil(per_row) as f32 * cell.y), Sense::hover());
        for (i, (glow, _)) in glows.iter().enumerate() {
            let r = Rect::from_min_size(area.min + vec2((i % per_row) as f32 * cell.x, (i / per_row) as f32 * cell.y), cell);
            let response = ui.interact(r.shrink(4.0), ui.scope_id().with(("glow", i)), Sense::click());
            let on = light.glow == *glow;
            let (hot, push) = (motion::heat(ui, &response), motion::press(ui, &response));
            let chosen = motion::ease(ui.ctx(), response.id.with("on"), on);
            let ink = mix(mix(Color32::from_rgb(176, 176, 176), TEXT, hot), accent(), chosen);
            let p = ui.painter();
            icons::draw_scaled(p, r.center_top() + vec2(0.0, 32.0), 36.0, 1.0 + hot * 0.1 + chosen * 0.06 - push * 0.15, glow_icon(*glow), ink);
            short(p, r.center_top() + vec2(0.0, 69.0), Align2::CENTER_CENTER, glow.name(), font(12.0), if on { TEXT } else { SOFT }, 92.0);
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, glow.name()));
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                light.glow = *glow;
            }
        }
        ui.add_space(6.0);
        let uses = gear.uses(light.glow);
        if uses.random && toggle_row(ui, "Random colors", "", light.random) {
            light.random = !light.random;
        }
        if uses.colors > 0 && !(uses.random && light.random) {
            row(ui, if uses.colors > 1 { "Colors" } else { "Color" }, "", 120.0, |ui| {
                ui.spacing_mut().interact_size = vec2(26.0, 26.0);
                // Drawn from the right.
                for color in light.colors[..uses.colors].iter_mut().rev() {
                    ui.color_edit_button_srgb(color);
                }
            });
        }
        if uses.speed {
            row(ui, "Speed", "", 200.0, |ui| {
                ComboBox::from_id_salt("speed").width(180.0).selected_text(light.speed.name()).show_ui(ui, |ui| {
                    Speed::ALL.iter().for_each(|s| _ = ui.selectable_value(&mut light.speed, *s, s.name()));
                });
            });
        }
        if uses.direction && toggle_row(ui, "Reverse direction", "", light.reverse) {
            light.reverse = !light.reverse;
        }
        if gear.brightness_step > 0 && light.glow != Glow::Off {
            row(ui, "Brightness", "", 330.0, |ui| {
                let step = gear.brightness_step as i32;
                let mut at = light.brightness as i32 / step;
                ui.add_sized(vec2(44.0, 24.0), egui::Label::new(format!("{}%", at * step)));
                ui.allocate_ui(vec2(ui.available_width(), 24.0), |ui| {
                    if bare_slider(ui, "Light brightness", &mut at, 0..=100 / step).changed() {
                        light.brightness = (at * step) as u8;
                    }
                });
            });
        }
        if light != before {
            self.gear.light = Some((light, None));
        }
        // Sent when the mouse is released, so dragging does not flood the device.
        if let Some((light, sent @ None)) = &mut self.gear.light
            && !ui.input(|i| i.pointer.any_down())
        {
            *sent = Some(Instant::now());
            let command = Command::SetGearLight(gear.id.clone(), zone, *light);
            self.send(command);
        }
    }
}

fn glow_icon(glow: Glow) -> Icon {
    match glow {
        Glow::React => Icon::Target,
        Glow::Comet => Icon::Speed,
        Glow::Ripple => Icon::Pulse,
        Glow::Quicksand => Icon::Gradient,
        Glow::Current => Icon::Bolt,
        Glow::Rain => Icon::Ambient,
        Glow::Mqa => Icon::Music,
        _ => effect_icon(glow.like()),
    }
}
