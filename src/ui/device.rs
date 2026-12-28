//! System Settings: the laptop's own page and its tabs.
use super::{App, Question, icons::{self, Icon}, theme::*, widgets::*};
use eframe::egui::{self, Align2, Color32, ComboBox, Rect, Sense, Shape, Stroke, StrokeKind, Ui, pos2, vec2};
use gmatrix::{
    audio::{End, Level, Meter},
    aura::{Effect, Lighting, Lights, Others, Speed},
    config::{Action, KEYS},
    gpu::GpuMode,
    painter::{self, Scene},
    service::{Command, Extra, HISTORY, Sample},
};
use std::time::{Duration, Instant};

const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Configuration,
    Memory,
    Gpu,
    Lighting,
    Audio,
    Power,
    Keys,
    Monitor,
    Other,
}
impl Tab {
    pub const ALL: [(Tab, &'static str); 9] = [
        (Tab::Configuration, "System Configuration"),
        (Tab::Memory, "Free up memory"),
        (Tab::Gpu, "GPU Performance"),
        (Tab::Lighting, "Lighting"),
        (Tab::Audio, "Audio"),
        (Tab::Power, "Power"),
        (Tab::Keys, "Key Assignment"),
        (Tab::Monitor, "Resource Monitor"),
        (Tab::Other, "Other"),
    ];
}

fn duration(seconds: u32) -> String {
    match seconds {
        0 => "Never".into(),
        s if s < 60 => format!("{s} seconds"),
        60 => "1 minute".into(),
        s if s < 3600 => format!("{} minutes", s / 60),
        3600 => "1 hour".into(),
        s => format!("{} hours", s / 3600),
    }
}

/// A list to pick one value from. A value from elsewhere is shown too.
fn pick<T: Copy + PartialEq>(ui: &mut Ui, id: &str, value: &mut T, all: &[T], name: impl Fn(T) -> String) {
    ComboBox::from_id_salt(id).width(130.0).selected_text(name(*value)).show_ui(ui, |ui| {
        for v in all {
            ui.selectable_value(value, *v, name(*v));
        }
    });
}

const LINES: [Color32; 9] = [
    Color32::from_rgb(255, 25, 41),
    Color32::from_rgb(255, 146, 43),
    Color32::from_rgb(255, 212, 59),
    Color32::from_rgb(81, 207, 102),
    Color32::from_rgb(56, 217, 169),
    Color32::from_rgb(77, 171, 247),
    Color32::from_rgb(132, 94, 247),
    Color32::from_rgb(240, 101, 149),
    Color32::from_rgb(206, 212, 218),
];

/// The sound level of the speaker and the microphone, for the rings on the Audio page.
#[derive(Default)]
pub struct Sound {
    meters: [Option<Meter>; 2],
    opened: Option<Instant>,
    levels: [f32; 2],
}
impl Sound {
    fn read(&mut self, ui: &Ui) -> [f32; 2] {
        // Opened again now and then, because the default device can change.
        if !cfg!(test) && self.opened.is_none_or(|t| t.elapsed().as_secs() >= 3) {
            self.meters = [End::Speaker, End::Microphone].map(Meter::open);
            self.opened = Some(Instant::now());
        }
        super::motion::keep_moving(ui.ctx());
        for (level, meter) in self.levels.iter_mut().zip(&self.meters) {
            // The ear hears loudness in steps, so quiet sounds are raised. It falls slowly, to be readable.
            let now = meter.as_ref().map_or(0.0, Meter::peak).sqrt();
            *level = now.max(*level * 0.86);
        }
        self.levels
    }
}

pub(super) fn effect_icon(effect: Effect) -> Icon {
    match effect {
        Effect::Static => Icon::Fixed,
        Effect::Zones => Icon::Zones,
        Effect::Breathing => Icon::Breath,
        Effect::ColorCycle => Icon::Cycle,
        Effect::Rainbow => Icon::Wave,
        Effect::Strobe => Icon::Strobe,
        Effect::Heatmap => Icon::Heat,
        Effect::BatteryLevel => Icon::Battery,
        Effect::Ambient => Icon::Ambient,
        Effect::Starry => Icon::Starry,
        Effect::Music => Icon::Music,
        Effect::MusicPulse => Icon::Pulse,
        Effect::GpuColor => Icon::Chip,
        Effect::Gradient => Icon::Gradient,
        Effect::Dark => Icon::Off,
    }
}

impl App {
    pub(super) fn system(&mut self, ui: &mut Ui) {
        tabs(ui, &Tab::ALL, &mut self.tab, 170.0);
        match self.tab {
            Tab::Configuration => self.configuration(ui),
            Tab::Memory => self.memory(ui),
            Tab::Gpu => self.gpu(ui),
            Tab::Lighting => self.lighting(ui),
            Tab::Audio => self.audio(ui),
            Tab::Power => self.power(ui),
            Tab::Keys => self.keys(ui),
            Tab::Monitor => self.monitor(ui),
            Tab::Other => self.other(ui),
        }
    }

    fn configuration(&mut self, ui: &mut Ui) {
        let s = &self.snap;
        let c = &s.config;
        let mut items: Vec<(Tile, Command)> = vec![];
        let mut add = |icon, name, about, on, command| items.push((Tile { icon, name, about, on }, command));
        add(Icon::Windows, "Win Key", "When off, the Windows key does nothing.", !c.lock_windows_key, Command::SetWindowsKeyLock(!c.lock_windows_key));
        add(Icon::Key, "ROG Key", "The ROG key and Fn keys do the jobs set in Key Assignment.", c.special_keys, Command::SetSpecialKeys(!c.special_keys));
        if let Some(on) = s.fn_lock {
            add(Icon::Function, "Function key", "When on, F1-F12 work without holding Fn.", on, Command::SetFnLock(!on));
        }
        add(Icon::Touchpad, "Touch Pad", "Press to turn the touchpad on or off.", false, Command::ToggleTouchpad);
        if let Some(on) = s.boot_sound {
            add(Icon::Sound, "Boot Up Sound", "The sound the laptop makes when it turns on.", on, Command::SetBootSound(!on));
        }
        add(Icon::Lid, "Stay awake with lid closed", "While plugged in, closing the lid does not put the laptop to sleep.", s.lid_awake, Command::SetLidAwake(!s.lid_awake));
        if s.panel.is_some() || c.panel_saver {
            add(Icon::Screen, "Panel Power Saver", "60 Hz on battery, and the highest refresh rate when plugged in.", c.panel_saver, Command::SetPanelSaver(!c.panel_saver));
        }
        if let Some(on) = s.overdrive {
            add(Icon::Speed, "Panel Overdrive", "Sharpens fast motion. Turn it off if you see bright trails.", on, Command::SetOverdrive(!on));
        }
        add(Icon::Sync, "Power mode synchronization", "Windows' own power mode follows the operating mode.", c.sync_power_mode, Command::SetSyncPowerMode(!c.sync_power_mode));
        let (tiles_list, mut commands): (Vec<_>, Vec<_>) = items.into_iter().unzip();
        if let Some(i) = tiles(ui, &tiles_list, false, 4) {
            self.send(commands.swap_remove(i));
        }
    }

    /// Keeps the app list current while a page shows it.
    fn keep_apps_listed(&mut self) {
        if self.apps_listed.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) {
            self.apps_listed = Some(Instant::now());
            self.send(Command::ListApps);
        }
    }

    fn app_table(&mut self, ui: &mut Ui, only_gpu: bool) {
        let apps: Vec<_> = self.snap.apps.iter().filter(|a| a.on_gpu || !only_gpu).cloned().collect();
        if apps.is_empty() {
            muted(ui, if only_gpu { "No apps are using the dedicated GPU." } else { "Reading running apps\u{2026}" });
        }
        for app in apps {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
            let p = ui.painter();
            p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, TRACK));
            let y = r.center().y;
            let count = if app.pids.len() > 1 { format!("{} ({})", app.name, app.pids.len()) } else { app.name.clone() };
            short(p, pos2(r.left() + 12.0, y), Align2::LEFT_CENTER, &count, font(13.0), TEXT, r.width() * 0.45);
            if app.on_gpu {
                text(p, pos2(r.left() + r.width() * 0.55, y), Align2::LEFT_CENTER, "GPU", font(12.0), accent());
            }
            let memory = format!("{:.0} MB", app.memory as f64 / (1 << 20) as f64);
            text(p, pos2(r.right() - 130.0, y), Align2::RIGHT_CENTER, memory, font(12.5), SOFT);
            if button_at(ui, Rect::from_min_size(pos2(r.right() - 100.0, y - 12.0), vec2(90.0, 24.0)), "Stop").clicked() {
                self.question = Some(Question::StopApp(app));
            }
        }
    }

    fn memory(&mut self, ui: &mut Ui) {
        self.keep_apps_listed();
        let c = &self.snap.cpu;
        let share = c.memory_used as f32 / c.memory_total.max(1) as f32;
        let used = format!("{:.1} of {:.1} GB in use", c.memory_used as f64 / GIB, c.memory_total as f64 / GIB);
        section(ui, "System memory");
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
        text(ui.painter(), r.left_top() + vec2(0.0, 10.0), Align2::LEFT_CENTER, used, font(13.0), SOFT);
        text(ui.painter(), r.right_top() + vec2(0.0, 10.0), Align2::RIGHT_CENTER, format!("{:.0}%", share * 100.0), font(13.0), SOFT);
        let bar = Rect::from_min_size(r.left_top() + vec2(0.0, 24.0), vec2(r.width(), 5.0));
        ui.painter().rect_filled(bar, 0.0, TRACK);
        across(ui.painter(), Rect::from_min_size(bar.min, vec2(bar.width() * share, 5.0)), cool(), accent());
        ui.horizontal(|ui| {
            if button(ui, "Free up memory").clicked() {
                self.send(Command::TrimMemory);
            }
            muted(ui, "Asks apps to give back memory they are not using. Nothing is closed.");
        });
        ui.add_space(12.0);
        section(ui, "Running apps");
        framed(ui, |ui| self.app_table(ui, false));
    }

    fn gpu(&mut self, ui: &mut Ui) {
        self.keep_apps_listed();
        section(ui, "GPU mode");
        let Some(current) = self.snap.gpu_mode else {
            muted(ui, "This laptop does not support switching graphics modes.");
            return;
        };
        let optimized = self.snap.config.gpu_optimized;
        let on = |m| current == m && !(optimized && m != GpuMode::Ultimate);
        let has = |m| self.snap.gpu_choices.contains(&m);
        let all = [
            Tile { icon: Icon::Bolt, name: "Ultimate", about: "The screen runs on the dedicated GPU. Fastest. Needs a restart.", on: on(GpuMode::Ultimate) },
            Tile { icon: Icon::Chip, name: "Standard", about: "Windows picks the GPU for each app.", on: on(GpuMode::Standard) },
            Tile { icon: Icon::Leaf, name: "Eco Mode", about: "Turns the dedicated GPU off for the longest battery life.", on: on(GpuMode::Eco) },
            Tile { icon: Icon::Auto, name: "Optimized", about: "Eco Mode on battery, Standard when plugged in.", on: optimized },
        ];
        // Not every laptop has all of them.
        let shown = [has(GpuMode::Ultimate), has(GpuMode::Standard), has(GpuMode::Eco), has(GpuMode::Eco)];
        let (at, items): (Vec<usize>, Vec<Tile>) = all.into_iter().enumerate().filter(|(i, _)| shown[*i]).unzip();
        let pending = self.snap.restart_pending;
        let clicked = ui.add_enabled_ui(!pending, |ui| tiles(ui, &items, true, 4)).inner;
        match clicked.map(|i| at[i]) {
            Some(3) => self.send(Command::SetGpuOptimized(!optimized)),
            Some(i) => {
                let target = [GpuMode::Ultimate, GpuMode::Standard, GpuMode::Eco][i];
                // The service refuses these two and explains why.
                let refused = matches!((current, target), (GpuMode::Ultimate, GpuMode::Eco) | (GpuMode::Eco, GpuMode::Ultimate));
                if refused || (target == current && optimized) {
                    self.send(Command::SetGpu(target));
                } else if target != current {
                    self.question = Some(Question::Gpu(target));
                }
            }
            None => {}
        }
        if pending {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("The change takes effect after a restart.").color(WARN));
                if button(ui, "Restart now").clicked() {
                    self.question = Some(Question::Restart);
                }
            });
        } else if current == GpuMode::Ultimate {
            muted(ui, "To use Eco Mode or Optimized, switch to Standard and restart first.");
        }
        // Only NVIDIA's driver tells which apps use it.
        if self.snap.gpu.as_ref().is_some_and(|g| !g.nvidia) {
            return;
        }
        ui.add_space(12.0);
        section(ui, "Apps using the dedicated GPU");
        ui.horizontal(|ui| {
            let any = self.snap.apps.iter().any(|a| a.on_gpu);
            if ui.add_enabled_ui(any, |ui| button(ui, "Stop all")).inner.clicked() {
                self.question = Some(Question::StopGpuApps);
            }
            if button(ui, "Refresh").clicked() {
                self.send(Command::ListApps);
            }
        });
        framed(ui, |ui| self.app_table(ui, true));
    }

    /// The four zone colors to draw for `light`: the real ones if the keyboard is being shown them now.
    pub(super) fn preview_colors(&self, ctx: &egui::Context, mut light: Lighting) -> [[u8; 3]; 4] {
        if painter::moves(light.effect) {
            super::motion::keep_moving(ctx);
        }
        if light == self.snap.config.lighting && let Some(colors) = painter::now() {
            return colors;
        }
        if matches!(self.snap.lights, Lights::Level | Lights::White) && light.effect != Effect::Dark {
            light.colors = [[255; 3]; 4];
        }
        if self.snap.lights == Lights::Level {
            light.effect = Effect::Static;
        }
        let scene = Scene {
            light,
            cpu_temp: self.snap.cpu_temp.unwrap_or(45),
            battery: self.snap.battery.percent.unwrap_or(100),
            gpu: self.snap.gpu_mode,
        };
        painter::preview(&scene, super::motion::clock(ctx))
    }

    /// The effect picker, also used by Aura Sync.
    pub(super) fn lighting(&mut self, ui: &mut Ui) {
        let lights = self.snap.lights;
        if lights == Lights::None {
            muted(ui, "No keyboard light was found that GMatrix can control.");
            return;
        }
        let effects = lights.effects();
        let saved = self.snap.config.lighting;
        let settled = |l: &(Lighting, Option<Instant>)| l.1.is_some_and(|t| l.0 == saved || t.elapsed().as_secs() >= 2);
        if self.light.as_ref().is_some_and(settled) {
            self.light = None;
        }
        let mut light = self.light.map_or(saved, |l| l.0);
        let before = light;
        let side = 284.0;
        let cell = vec2(90.0, 104.0);
        let room = ui.available_width() - side - 20.0;
        let per_row = ((room / cell.x) as usize).clamp(3, 8);
        let grid = 34.0 + effects.len().div_ceil(per_row) as f32 * cell.y;
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), (grid + 196.0).max(430.0)), Sense::hover());
        // Pointing at an effect shows it in the preview without choosing it.
        let mut pointed = None;
        let left = Rect::from_min_size(area.min, vec2(area.width() - side - 20.0, area.height()));
        super::home::within(ui, left, |ui| {
            section(ui, if effects.is_empty() { "Keyboard backlight" } else { "Basic Effects" });
            if effects.is_empty() {
                muted(ui, "This keyboard has brightness levels, but no colors or effects.");
            }
            let top = ui.cursor().min + vec2(0.0, 8.0);
            for (i, effect) in effects.iter().copied().enumerate() {
                let r = Rect::from_min_size(top + vec2((i % per_row) as f32 * cell.x, (i / per_row) as f32 * cell.y), cell);
                let response = ui.interact(r.shrink(4.0), ui.scope_id().with(("effect", i)), Sense::click());
                let on = light.effect == effect;
                let (hot, push) = (super::motion::heat(ui, &response), super::motion::press(ui, &response));
                let chosen = super::motion::ease(ui.ctx(), response.id.with("on"), on);
                let p = ui.painter();
                let ink = mix(mix(Color32::from_rgb(176, 176, 176), TEXT, hot), accent(), chosen);
                let size = 1.0 + hot * 0.1 + chosen * 0.06 - push * 0.15;
                icons::draw_scaled(p, r.center_top() + vec2(0.0, 36.0), 42.0, size, effect_icon(effect), ink);
                short(p, r.center_top() + vec2(0.0, 80.0), Align2::CENTER_CENTER, effect.name(), font(12.0), if on { TEXT } else { SOFT }, 88.0);
                response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, effect.name()));
                if response.hovered() {
                    pointed = Some(effect);
                }
                if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                    light.effect = effect;
                }
            }
        });
        let shown = Lighting { effect: pointed.unwrap_or(light.effect), ..light };
        let stage = Rect::from_min_size(area.min + vec2(0.0, grid + 4.0), vec2(room, 188.0));
        section_at(ui, stage.min, &if effects.is_empty() { "Preview".into() } else { format!("Preview: {}", shown.effect.name()) });
        let size = vec2(stage.width().min(560.0), 156.0);
        let zones = self.preview_colors(ui.ctx(), shown);
        let level = [0.0, 0.45, 0.72, 1.0][shown.brightness.min(3) as usize];
        let level = super::motion::glide(ui.ctx(), ui.scope_id().with("preview level"), level, 12.0, 0.01);
        keyboard(ui.painter(), Rect::from_min_size(stage.min + vec2(0.0, 32.0), size), &zones, level);
        let right = area.right() - side;
        let half = (side - 14.0) / 2.0;
        if button_at(ui, Rect::from_min_size(pos2(right, area.top()), vec2(half, 25.0)), "Settings").clicked() {
            self.lights_from = self.page;
            self.page = super::Page::Lights;
        }
        if button_at(ui, Rect::from_min_size(pos2(right + half + 14.0, area.top()), vec2(half, 25.0)), "Reset to default").clicked() {
            light = Lighting { states: light.states, others: light.others, ..Default::default() };
        }
        let panel = Rect::from_min_max(pos2(right, area.top() + 38.0), pos2(area.right(), area.top() + 410.0));
        ui.painter().rect(panel, 0.0, WELL, Stroke::new(1.0, LINE), StrokeKind::Inside);
        brackets(ui.painter(), panel, 7.0, Stroke::new(1.5, SOFT));
        super::home::within(ui, panel.shrink(18.0), |ui| {
            ui.label(egui::RichText::new(if effects.is_empty() { "Backlight" } else { light.effect.name() }).font(bold(13.5)));
            ui.separator();
            if !light.effect.about().is_empty() {
                muted(ui, light.effect.about());
            }
            ui.add_space(6.0);
            let count = lights.colors(light.effect);
            if count > 0 {
                ui.label("Color");
                ui.horizontal(|ui| {
                    ui.spacing_mut().interact_size = vec2(26.0, 26.0);
                    for color in &mut light.colors[..count] {
                        ui.color_edit_button_srgb(color);
                    }
                });
                if light.effect == Effect::Zones {
                    muted(ui, "From the left to the right of the keyboard.");
                }
                ui.add_space(8.0);
            }
            if !effects.is_empty() && light.effect.has_speed() {
                let mut at = Speed::ALL.iter().position(|s| *s == light.speed).unwrap_or(1) as i32;
                stops(ui, "Speed", &mut at, 2, |v| Speed::ALL[v as usize].name().into());
                light.speed = Speed::ALL[at as usize];
            }
        });
        let foot = Rect::from_min_max(pos2(panel.left() + 18.0, panel.bottom() - 84.0), panel.max - vec2(18.0, 10.0));
        ui.painter().line_segment([foot.left_top(), foot.right_top()], Stroke::new(1.0, LINE));
        super::home::within(ui, foot.translate(vec2(0.0, 8.0)), |ui| {
            let mut level = light.brightness as i32;
            stops(ui, "BRIGHTNESS", &mut level, 3, |v| format!("{}%", [0, 33, 67, 100][v as usize]));
            light.brightness = level as u8;
        });
        if light.effect.is_live() && !effects.is_empty() {
            muted(ui, "GMatrix draws this effect, so keep it open. It can stay in the tray.");
        }
        // Applied when the mouse is released, so dragging does not flood the keyboard.
        if light != before {
            self.light = Some((light, None));
        }
        if let Some((light, sent @ None)) = &mut self.light {
            if !ui.input(|i| i.pointer.any_down()) {
                *sent = Some(Instant::now());
                let command = Command::SetLighting(*light);
                self.send(command);
            }
        }
    }

    /// When the lights may be on, like Armoury Crate's General Settings for lighting.
    pub(super) fn light_settings(&mut self, ui: &mut Ui) {
        ui.label("Select and set your light zone status based on the system state.");
        ui.add_space(10.0);
        let mut light = self.snap.config.lighting;
        let mut other = light.other_states();
        let others = self.snap.other_lights;
        let groups = [("Keyboard", &mut light.states), (others.name(), &mut other)];
        for (name, st) in groups.into_iter().take(if others == Others::None { 1 } else { 2 }) {
            section(ui, name);
            ui.push_id(name, |ui| framed(ui, |ui| {
                let states = [
                    ("Boot up", "While the laptop starts", &mut st.boot),
                    ("Awake", "While you use the laptop", &mut st.awake),
                    ("Battery", "Also awake on battery", &mut st.battery),
                    ("Sleep", "While the laptop sleeps", &mut st.sleep),
                    ("Shut down", "While the laptop turns off", &mut st.shutdown),
                ];
                ui.columns(states.len(), |columns| {
                    for (ui, (state, about, on)) in columns.iter_mut().zip(states) {
                        if check(ui, state, *on, accent()) {
                            *on = !*on;
                        }
                        muted(ui, about);
                    }
                });
            }));
            ui.add_space(12.0);
        }
        let saved = self.snap.config.lighting;
        if others != Others::None && (light.states != saved.states || other != saved.other_states()) {
            // From the first change on, the two no longer follow each other.
            light.others = Some(other);
        }
        if light != self.snap.config.lighting {
            self.send(Command::SetLighting(light));
        }
        section(ui, "Backlight timeout");
        let mut timeouts = self.snap.config.light_timeouts;
        for (i, name, about) in [(0, "When plugged in", "Turns the lights off when you have not used the keyboard or mouse for this long."), (1, "On battery", "The same while the laptop runs on battery.")] {
            row(ui, name, about, 150.0, |ui| pick(ui, "light timeout", &mut timeouts[i], &[0, 15, 30, 60, 120, 300, 600], |s| duration(s)));
        }
        if timeouts != self.snap.config.light_timeouts {
            self.send(Command::SetLightTimeouts(timeouts));
        }
    }

    /// Small settings of the laptop and of Windows. Those this laptop does not have are left out.
    fn other(&mut self, ui: &mut Ui) {
        let (x, c) = (self.snap.extras.clone(), self.snap.config.clone());
        let mut send = vec![];
        section(ui, "Display and graphics");
        if let Some(memory) = &x.graphics_memory {
            let mut choice = x.memory_chosen.or(memory.current).unwrap_or(usize::MAX);
            let before = choice;
            let all: Vec<usize> = (0..memory.choices.len()).collect();
            let about = if x.memory_chosen.is_some() { "Restart the laptop to use the new size." } else { "Taken from the laptop's memory for the processor's own graphics. A change needs a restart." };
            let mut restart = false;
            row(ui, "Memory for the integrated graphics", about, 250.0, |ui| {
                pick(ui, "graphics memory", &mut choice, &all, |i| memory.choices.get(i).map_or("Unknown".into(), |m| m.name()));
                restart = x.memory_chosen.is_some() && button(ui, "Restart now").clicked();
            });
            if choice != before {
                self.question = Some(Question::GraphicsMemory(choice, memory.choices[choice].name()));
            }
            if restart {
                self.question = Some(Question::Restart);
            }
        }
        if let Some(now) = x.optimal_brightness {
            let mut choice = now;
            row(ui, "Optimal display brightness", "The screen saves power by dimming dark pictures.", 150.0, |ui| {
                pick(ui, "optimal brightness", &mut choice, &[0, 1, 2], |i| ["Off", "Always", "On battery"][i.min(2) as usize].into())
            });
            if choice != now {
                send.push(Command::SetExtra(Extra::OptimalBrightness(choice)));
            }
        }
        if let Some(on) = self.snap.overdrive {
            if toggle_row(ui, "Turn off screen overdrive", "Overdrive sharpens fast motion, but can leave bright trails.", !on) {
                send.push(Command::SetOverdrive(!on));
            }
        }
        if self.snap.gpu_choices.contains(&GpuMode::Eco) {
            if x.nvidia_services && toggle_row(ui, "Stop NVIDIA's services while the GPU is off", "They start again with the GPU. Windows asks for your approval each time.", c.nvidia_services) {
                send.push(Command::SetExtra(Extra::NvidiaServices(!c.nvidia_services)));
            }
            if x.nvidia_services && toggle_row(ui, "Stop all apps that use the GPU when switching to Eco", "They are closed without asking, so save your work before you switch.", c.stop_gpu_apps) {
                send.push(Command::SetExtra(Extra::StopGpuApps(!c.stop_gpu_apps)));
            }
            if x.tells_charger && toggle_row(ui, "Keep the GPU off on a USB-C charger", "For the Optimized graphics mode. The laptop's own charger still turns the GPU on.", c.eco_on_usb_c) {
                send.push(Command::SetExtra(Extra::EcoOnUsbC(!c.eco_on_usb_c)));
            }
        }
        ui.add_space(12.0);
        section(ui, "Power and sleep");
        if let Some(off) = x.link_saving_off {
            if toggle_row(ui, "Turn off PCIe power saving while plugged in", "Windows' Link State Power Management. Off can prevent small stutters.", off) {
                send.push(Command::SetExtra(Extra::LinkSavingOff(!off)));
            }
        }
        if let Some(off) = x.standby_network_off {
            if toggle_row(ui, "Turn off the network in Modern Standby", "Saves battery while the laptop sleeps, but no mail or messages arrive.", off) {
                send.push(Command::SetExtra(Extra::StandbyNetworkOff(!off)));
            }
        }
        if toggle_row(ui, "Automatic clamshell mode", "With a monitor and the charger connected, closing the lid does not put the laptop to sleep.", c.clamshell) {
            send.push(Command::SetExtra(Extra::Clamshell(!c.clamshell)));
        }
        match x.hibernate_after {
            Some(now) => {
                let mut minutes = now;
                row(ui, "Hibernate after sleeping on battery for", "The laptop then uses no battery at all, and starts a little slower.", 150.0, |ui| {
                    pick(ui, "hibernate", &mut minutes, &[0, 15, 30, 60, 120, 180, 360, 720, 1440], |m| if m == 0 { "Off".into() } else { duration(m * 60) })
                });
                if minutes != now {
                    send.push(Command::SetExtra(Extra::HibernateAfter(minutes)));
                }
            }
            None => {
                row(ui, "Hibernate after sleeping on battery", "Hibernation is turned off in Windows.", 10.0, |_| {});
            }
        }
        ui.add_space(12.0);
        section(ui, "Sound and window");
        if let Some(on) = self.snap.boot_sound {
            if toggle_row(ui, "Boot sound", "The sound the laptop makes when it turns on.", on) {
                send.push(Command::SetBootSound(!on));
            }
        }
        if toggle_row(ui, "Keep GMatrix above other windows", "The window stays visible while you work in other apps.", c.always_on_top) {
            send.push(Command::SetExtra(Extra::AlwaysOnTop(!c.always_on_top)));
        }
        send.into_iter().for_each(|command| self.send(command));
        ui.add_space(12.0);
        self.asus_services(ui);
    }

    fn audio(&mut self, ui: &mut Ui) {
        let ends = [
            (End::Speaker, Icon::Sound, "Speaker", "speaker", self.snap.speaker),
            (End::Microphone, Icon::Mic, "Microphone", "microphone", self.snap.microphone),
        ];
        let peaks = self.sound.read(ui);
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 466.0), Sense::hover());
        let width = (area.width() - 20.0) / 2.0;
        for (i, (end, icon, name, word, level)) in ends.into_iter().enumerate() {
            let r = Rect::from_min_size(area.min + vec2(i as f32 * (width + 20.0), 0.0), vec2(width, area.height()));
            let p = ui.painter();
            panel(p, r);
            icons::draw(p, r.min + vec2(32.0, 32.0), 26.0, icon, TEXT);
            text(p, r.min + vec2(56.0, 24.0), Align2::LEFT_CENTER, name, bold(14.5), TEXT);
            let device = self.snap.sound_names[i].as_deref().unwrap_or("Default device");
            let device = if level.is_some() { device } else { "Not found" };
            short(p, r.min + vec2(56.0, 42.0), Align2::LEFT_CENTER, device, font(12.0), MUTED, width - 76.0);
            let center = pos2(r.center().x, r.top() + 168.0);
            let Some(level) = level else {
                dial(p, center, 78.0, 0.0, 0.0, false);
                centered(p, center - vec2(0.0, 8.0), &format!("Windows has no default {word}."), font(12.5), MUTED, 120.0, 3);
                continue;
            };
            let share = super::motion::glide(ui.ctx(), ui.scope_id().with(("dial", i)), level.percent as f32 / 100.0, 18.0, 0.003);
            dial(p, center, 78.0, share, if level.muted { 0.0 } else { peaks[i] }, !level.muted);
            text(p, center - vec2(0.0, 6.0), Align2::CENTER_CENTER, format!("{}%", level.percent), bold(30.0), if level.muted { MUTED } else { TEXT });
            let state = if level.muted { ("Muted", accent()) } else { ("Volume", MUTED) };
            text(p, center + vec2(0.0, 20.0), Align2::CENTER_CENTER, state.0, font(12.5), state.1);
            let hint = if i == 0 { "The outer ring shows the sound playing now." } else { "The outer ring moves while an app uses the microphone." };
            text(p, pos2(r.center().x, r.top() + 268.0), Align2::CENTER_CENTER, hint, font(12.0), MUTED);
            let low = Rect::from_min_max(pos2(r.left() + 20.0, r.top() + 288.0), r.max - vec2(20.0, 12.0));
            super::home::within(ui, low, |ui| {
                let mut v = level.percent as i32;
                if slider(ui, &format!("{name} volume"), &mut v, 0..=100, 1, |v| format!("{v}%")).changed() {
                    self.send(Command::SetVolume(end, Level { percent: v as u8, ..level }));
                }
                let p = ui.painter();
                p.line_segment([pos2(low.left(), low.top() + 60.0), pos2(low.right(), low.top() + 60.0)], Stroke::new(1.0, TRACK));
                let mute = format!("Mute {word}");
                text(p, pos2(low.left() + 5.0, low.top() + 84.0), Align2::LEFT_CENTER, &mute, font(13.0), TEXT);
                if toggle_at(ui, pos2(low.right() - 5.0, low.top() + 84.0), &mute, level.muted) {
                    self.send(Command::SetVolume(end, Level { muted: !level.muted, ..level }));
                }
                let p = ui.painter();
                p.line_segment([pos2(low.left(), low.top() + 106.0), pos2(low.right(), low.top() + 106.0)], Stroke::new(1.0, TRACK));
                let at = pos2(low.left() + 5.0, low.top() + 128.0);
                if end == End::Microphone {
                    let note = "ASUS's AI noise cancelling is part of ASUS's own software and is not included.";
                    let words = p.layout(note.into(), font(12.0), MUTED, low.width() - 10.0);
                    p.galley(at - vec2(0.0, 10.0), words, MUTED);
                } else if let Some(on) = self.snap.boost {
                    text(p, at, Align2::LEFT_CENTER, "Sound boost", font(13.0), TEXT);
                    short(p, at + vec2(0.0, 18.0), Align2::LEFT_CENTER, "Makes quiet sound louder. Loud sound stays the same.", font(12.0), MUTED, low.width() - 70.0);
                    if toggle_at(ui, pos2(low.right() - 5.0, at.y + 8.0), "Sound boost", on) {
                        self.send(Command::SetBoost(!on));
                    }
                }
            });
        }
    }

    fn power(&mut self, ui: &mut Ui) {
        section(ui, "Battery care");
        ui.add_space(4.0);
        let state = self.snap.battery;
        let saved = self.snap.config.charge_limit;
        let supported = self.snap.charge_limit_supported;
        let limit = self.limit.or(saved);
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 262.0), Sense::hover());
        let side = (area.width() * 0.31).clamp(260.0, 340.0);
        let left = Rect::from_min_size(area.min, vec2(side, area.height()));
        panel(ui.painter(), left);
        let share = state.percent.unwrap_or(0) as f32 / 100.0;
        let charging = state.plugged_in && state.watts > 0.5;
        if charging {
            super::motion::keep_moving(ui.ctx());
        }
        let sweep = charging.then(|| (super::motion::clock(ui.ctx()) / 1.8).fract() as f32);
        let p = ui.painter();
        let shape = Rect::from_center_size(left.center_top() + vec2(4.0, 96.0), vec2(side - 64.0, 92.0));
        battery(p, shape, share, limit.filter(|_| supported).map(|l| l as f32 / 100.0), sweep);
        let percent = state.percent.map_or("--".into(), |v| format!("{v}%"));
        text(p, left.center_top() + vec2(0.0, 182.0), Align2::CENTER_CENTER, percent, bold(32.0), TEXT);
        let flow = match (state.percent, state.plugged_in) {
            (None, _) => "No battery was found".into(),
            _ if charging => format!("Charging with {:.0} W", state.watts),
            (_, true) => "Plugged in, not charging".into(),
            _ => format!("On battery, using {:.0} W", state.watts.abs()),
        };
        let words = text(p, left.center_top() + vec2(10.0, 218.0), Align2::CENTER_CENTER, flow, font(13.0), SOFT);
        icons::draw(p, pos2(words.left() - 14.0, words.center().y), 18.0, if state.plugged_in { Icon::Plug } else { Icon::Battery }, SOFT);

        let right = Rect::from_min_max(pos2(left.right() + 20.0, area.top()), area.max);
        super::home::within(ui, right, |ui| {
            if !supported {
                return muted(ui, "This laptop does not support a charge limit.");
            }
            let on = |v| saved == Some(v);
            let plans = [
                Tile { icon: Icon::Battery, name: "Full capacity", about: "Charges to 100%. For days away from a socket.", on: on(100) },
                Tile { icon: Icon::Balance, name: "Balanced", about: "Stops at 80%. Good for most days.", on: on(80) },
                Tile { icon: Icon::Care, name: "Maximum lifespan", about: "Stops at 60%. Best when always plugged in.", on: on(60) },
            ];
            if let Some(i) = wide_tiles(ui, &plans, true, 3) {
                self.limit = None;
                self.send(Command::SetChargeLimit([100, 80, 60][i]));
            }
            ui.add_space(8.0);
            let mut limit = limit.unwrap_or(100) as i32;
            if slider(ui, "Stop charging at", &mut limit, 40..=100, 5, |v| format!("{v}%")).changed() {
                self.limit = Some(limit as u8);
            }
            ui.horizontal(|ui| {
                let changed = saved != Some(limit as u8);
                if ui.add_enabled_ui(changed, |ui| button(ui, "Apply limit")).inner.clicked() {
                    self.send(Command::SetChargeLimit(limit as u8));
                    self.limit = None;
                }
                muted(ui, match saved {
                    Some(l) => format!("Set to {l}%. Stopping early slows battery wear."),
                    None => "No limit was set here yet. The laptop does not report one.".into(),
                });
            });
        });
        ui.add_space(10.0);
        ui.spacing_mut().item_spacing.x = 20.0;
        let once = self.snap.config.charge_full_once;
        ui.columns(2, |ui| {
            if supported && toggle_row(&mut ui[0], "Charge to 100% once", "Your limit returns when the battery is full.", once) {
                self.send(Command::SetChargeFullOnce(!once));
            }
            if row(&mut ui[supported as usize], "Battery report", "Battery wear and use, opened in your browser.", 110.0, |ui| button(ui, "Open").clicked()) {
                self.send(Command::BatteryReport);
            }
        });
        ui.add_space(12.0);
        section(ui, "Switch operating mode automatically");
        let (mut plugged_in, mut on_battery) = (self.snap.config.plugged_in, self.snap.config.on_battery);
        let before = (plugged_in, on_battery);
        ui.columns(2, |ui| {
            row(&mut ui[0], "When plugged in", "Used on the charger.", 190.0, |ui| self.mode_choice(ui, "plugged in", &mut plugged_in));
            row(&mut ui[1], "On battery", "Used without the charger.", 190.0, |ui| self.mode_choice(ui, "on battery", &mut on_battery));
        });
        if (plugged_in, on_battery) != before {
            self.send(Command::SetAutoModes { plugged_in, on_battery });
        }
    }

    pub(super) fn mode_choice(&self, ui: &mut Ui, id: &str, value: &mut Option<u32>) {
        let shown = value.and_then(|id| self.profile(id)).map_or("Do not change", |p| p.name.as_str());
        ComboBox::from_id_salt(id).width(170.0).selected_text(shown).show_ui(ui, |ui| {
            ui.selectable_value(value, None, "Do not change");
            for p in &self.snap.config.profiles {
                ui.selectable_value(value, Some(p.id), &p.name);
            }
        });
    }

    pub(super) fn keys(&mut self, ui: &mut Ui) {
        section(ui, "Special keys");
        if !self.snap.config.special_keys {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("GMatrix is not using the special keys yet.").color(WARN));
                if button(ui, "Turn on").clicked() {
                    self.send(Command::SetSpecialKeys(true));
                }
            });
        }
        for (key, name, _) in KEYS {
            let now = self.snap.config.action(key);
            let mut next = now.clone();
            let mut pick = false;
            row(ui, name, "", 270.0, |ui| {
                ComboBox::from_id_salt(name).width(250.0).height(480.0).selected_text(now.name()).show_ui(ui, |ui| {
                    for action in Action::SIMPLE {
                        let label = action.name();
                        ui.selectable_value(&mut next, action, label);
                    }
                    for m in &self.snap.config.macros {
                        let action = Action::Macro(m.name.clone());
                        let label = action.name();
                        ui.selectable_value(&mut next, action, label);
                    }
                    pick = ui.selectable_label(false, "Open a program\u{2026}").clicked();
                });
            });
            if pick {
                if let Some(path) = rfd::FileDialog::new().add_filter("Programs", &["exe"]).pick_file() {
                    next = Action::Program(path);
                }
            }
            if next != now {
                self.send(Command::SetAction(key, next));
            }
        }
    }

    fn monitor(&mut self, ui: &mut Ui) {
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 400.0), Sense::hover());
        let plot = Rect::from_min_max(area.min + vec2(0.0, 40.0), area.max - vec2(260.0, 0.0));
        super::home::within(ui, Rect::from_min_size(area.min, vec2(plot.width(), 34.0)), |ui| {
            ui.horizontal(|ui| {
                ui.label("Show the last");
                ComboBox::from_id_salt("minutes").width(100.0).selected_text(format!("{} min", self.minutes)).show_ui(ui, |ui| {
                    for m in [1, 3, 5] {
                        ui.selectable_value(&mut self.minutes, m, format!("{m} min"));
                    }
                });
                let logging = self.snap.logging.is_some();
                if button(ui, if logging { "Stop recording" } else { "Record\u{2026}" }).clicked() {
                    if logging {
                        self.send(Command::LogTo(None));
                    } else if let Some(path) = rfd::FileDialog::new().set_file_name("GMatrix readings.csv").add_filter("CSV file", &["csv"]).save_file() {
                        self.send(Command::LogTo(Some(path)));
                    }
                }
                if logging {
                    ui.label(egui::RichText::new("Recording").color(RED));
                }
            });
        });
        let p = ui.painter();
        p.rect(plot, 0.0, WELL, Stroke::new(1.0, LINE), StrokeKind::Inside);
        for i in 1..5 {
            let y = plot.top() + plot.height() * i as f32 / 5.0;
            p.line_segment([pos2(plot.left(), y), pos2(plot.right(), y)], Stroke::new(1.0, Color32::from_rgb(38, 38, 38)));
        }
        let count = (self.minutes * 60).min(HISTORY);
        let samples: Vec<&Sample> = self.snap.history.iter().rev().take(count).collect();
        for (i, scale) in Sample::SCALE.iter().enumerate().filter(|(i, _)| self.charts[*i]) {
            let at = |(n, s): (usize, &&Sample)| {
                let share = (s.values()[i] / scale).clamp(0.0, 1.0);
                pos2(plot.right() - n as f32 / (count - 1) as f32 * plot.width(), plot.bottom() - share * (plot.height() - 4.0) - 2.0)
            };
            p.add(Shape::line(samples.iter().enumerate().map(at).collect(), Stroke::new(1.6, LINES[i])));
        }
        let now = self.snap.history.back().copied().unwrap_or_default().values();
        super::home::within(ui, Rect::from_min_max(pos2(plot.right() + 20.0, area.top() + 40.0), area.max), |ui| {
            for (i, (name, unit)) in Sample::NAMES.iter().enumerate() {
                if check(ui, &format!("{name}: {:.0} {unit}", now[i]), self.charts[i], LINES[i]) {
                    self.charts[i] = !self.charts[i];
                }
            }
        });
        muted(ui, format!("Each line has its own scale: usage to 100%, temperature to {:.0}\u{b0}C, CPU to {:.0} MHz, GPU to {:.0} MHz and {:.0} W.", Sample::SCALE[2], Sample::SCALE[1], Sample::SCALE[4], Sample::SCALE[6]));
        ui.add_space(8.0);
        if row(ui, "Overlay", "Live readings on top of games. Choose what it shows, its size and its colors.", 140.0, |ui| button(ui, "Open").clicked()) {
            self.page = super::Page::Overlay;
        }
    }
}
