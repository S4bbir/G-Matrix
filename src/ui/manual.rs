use super::{App, Question, home::within, icons::{self, Icon}, motion, theme::*, widgets::*};
use eframe::egui::{self, Align2, Color32, ComboBox, Rect, Sense, Shape, Stroke, StrokeKind, TextEdit, Ui, pos2, vec2};
use g_matrix::{
    fans::{CURVE_TEMPS, Curve, Fan, GUARD_FROM, Mode},
    service::Command,
    tuning::{self, Profile},
    windows_power::{BOOST_NAMES, PowerMode},
};

#[derive(Default)]
pub struct Editor {
    pub id: Option<u32>,
    /// The profile with changes that are not saved yet.
    draft: Option<Profile>,
}

/// A name with a control beside it, for the narrow columns.
fn field<R>(ui: &mut Ui, name: &str, add: impl FnOnce(&mut Ui, f32) -> R) -> R {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::hover());
    text(ui.painter(), r.left_center(), Align2::LEFT_CENTER, name, font(13.0), TEXT);
    let area = Rect::from_min_max(pos2(r.left() + 92.0, r.top()), r.max);
    ui.push_id(name, |ui| within(ui, area, |ui| add(ui, area.width() - 4.0))).inner
}
fn choice<T: PartialEq + Copy>(ui: &mut Ui, name: &str, value: &mut Option<T>, none: &str, items: &[(T, &str)]) {
    let shown = value.and_then(|v| items.iter().find(|(i, _)| *i == v)).map_or(none, |(_, n)| n);
    field(ui, name, |ui, width| {
        ComboBox::from_id_salt(name).width(width).truncate().selected_text(shown).show_ui(ui, |ui| {
            ui.selectable_value(value, None, none);
            for (item, label) in items {
                ui.selectable_value(value, Some(*item), *label);
            }
        });
    });
}

/// The fan chart. Returns the curve after dragging a point.
fn chart(ui: &mut Ui, r: Rect, name: &str, curve: Curve, floor: Option<Curve>, now: Option<u16>) -> Option<Curve> {
    let plot = Rect::from_min_max(r.min + vec2(34.0, 10.0), r.max - vec2(20.0, 22.0));
    let x = |t: f32| plot.left() + (t - 25.0) / 85.0 * plot.width();
    let y = |v: f32| plot.bottom() - v / 100.0 * plot.height();
    let p = ui.painter();
    for i in (0..=10).step_by(2) {
        let at = y(i as f32 * 10.0);
        p.line_segment([pos2(plot.left(), at), pos2(plot.right(), at)], Stroke::new(1.0, Color32::from_rgb(44, 44, 44)));
        if i > 0 {
            text(p, pos2(plot.left() - 10.0, at), Align2::RIGHT_CENTER, format!("{}%", i * 10), font(10.5), SOFT);
        }
    }
    for t in (30..=110).step_by(10) {
        let at = x(t as f32);
        p.line_segment([pos2(at, plot.top()), pos2(at, plot.bottom())], Stroke::new(1.0, Color32::from_rgb(44, 44, 44)));
        text(p, pos2(at, plot.bottom() + 12.0), Align2::CENTER_CENTER, t, font(10.5), SOFT);
    }
    text(p, pos2(r.right() - 5.0, plot.bottom() + 12.0), Align2::CENTER_CENTER, "\u{b0}C", font(10.5), SOFT);
    p.line_segment([plot.left_bottom(), plot.right_bottom()], Stroke::new(1.0, LINE));
    if let Some(floor) = floor {
        let from = CURVE_TEMPS.iter().position(|t| *t >= GUARD_FROM).unwrap_or(0);
        for i in from..7 {
            let (a, b) = (i, i + 1);
            let shape = vec![
                pos2(x(CURVE_TEMPS[a] as f32), y(floor.0[a] as f32)),
                pos2(x(CURVE_TEMPS[b] as f32), y(floor.0[b] as f32)),
                pos2(x(CURVE_TEMPS[b] as f32), y(0.0)),
                pos2(x(CURVE_TEMPS[a] as f32), y(0.0)),
            ];
            p.add(Shape::convex_polygon(shape, Color32::from_rgb(48, 20, 23), Stroke::NONE));
        }
    }
    if let Some(t) = now.filter(|t| (25..=110).contains(t)) {
        p.line_segment([pos2(x(t as f32), plot.top()), pos2(x(t as f32), plot.bottom())], Stroke::new(1.0, RED));
    }
    // The line glides when another curve is loaded, and follows the mouse at once while dragging.
    let dragging = ui.input(|i| i.pointer.any_down());
    let speeds: [f32; 8] = std::array::from_fn(|i| {
        let (id, to) = (ui.scope_id().with(("speed", i)), curve.0[i] as f32);
        if dragging { motion::put(ui.ctx(), id, to) } else { motion::glide(ui.ctx(), id, to, 14.0, 0.2) }
    });
    let points: Vec<_> = (0..8).map(|i| pos2(x(CURVE_TEMPS[i] as f32), y(speeds[i]))).collect();
    for pair in points.windows(2) {
        let mut mesh = egui::Mesh::default();
        for (at, color) in [(pair[0], 70), (pair[1], 70), (pos2(pair[1].x, plot.bottom()), 6), (pos2(pair[0].x, plot.bottom()), 6)] {
            mesh.colored_vertex(at, RED.gamma_multiply(color as f32 / 255.0));
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        p.add(Shape::mesh(mesh));
    }
    p.add(Shape::line(points.clone(), Stroke::new(1.6, TEXT)));
    let mut edited = None;
    let column = plot.width() / 85.0 * 10.0;
    for (i, at) in points.into_iter().enumerate() {
        let area = Rect::from_min_max(pos2(at.x - column / 2.0, plot.top() - 6.0), pos2(at.x + column / 2.0, plot.bottom() + 6.0));
        let response = ui.interact(area, ui.scope_id().with(("point", i)), Sense::click_and_drag());
        let mut value = curve.0[i] as i32;
        if let Some(pointer) = response.interact_pointer_pos() {
            value = ((plot.bottom() - pointer.y) / plot.height() * 100.0).round() as i32;
            response.request_focus();
        }
        if response.has_focus() {
            let filter = egui::EventFilter { vertical_arrows: true, ..Default::default() };
            ui.memory_mut(|m| m.set_focus_lock_filter(response.id, filter));
            ui.input(|k| {
                value += k.num_presses(egui::Key::ArrowUp) as i32;
                value -= k.num_presses(egui::Key::ArrowDown) as i32;
            });
        }
        let live = response.hovered() || response.has_focus();
        let size = 6.0 + 4.0 * motion::heat(ui, &response);
        ui.painter().rect_filled(Rect::from_center_size(at, vec2(size, size)), 0.0, if live { RED } else { TEXT });
        if live {
            text(ui.painter(), at - vec2(0.0, 14.0), Align2::CENTER_CENTER, format!("{}%", curve.0[i]), font(11.0), TEXT);
        }
        response.widget_info(|| egui::WidgetInfo::slider(true, value as f64, format!("{name} speed at {} degrees", CURVE_TEMPS[i])));
        response.on_hover_cursor(egui::CursorIcon::ResizeVertical);
        let value = value.clamp(0, 100) as u8;
        if value != curve.0[i] {
            let mut next = curve;
            // Neighbours follow so the fan never slows down as it gets hotter.
            for (n, power) in next.0.iter_mut().enumerate() {
                *power = if n < i { (*power).min(value) } else if n > i { (*power).max(value) } else { value };
            }
            edited = Some(next.made_safe(floor));
        }
    }
    edited
}

impl App {
    fn manual_id(&self) -> u32 {
        let id = self.manual.id.filter(|id| self.profile(*id).is_some());
        let id = id.or(self.snap.active().filter(|id| *id >= tuning::FIRST_MANUAL));
        id.or(self.snap.config.manuals().next().map(|p| p.id)).unwrap_or(tuning::FIRST_MANUAL)
    }

    /// The mode picker beside the page title.
    pub(super) fn manual_choice(&mut self, ui: &mut Ui, r: Rect) {
        let id = self.manual_id();
        let Some((name, own)) = self.profile(id).map(|p| (p.name.clone(), p.is_manual())) else { return };
        within(ui, r, |ui| {
            ui.horizontal(|ui| {
                let mut chosen = id;
                ComboBox::from_id_salt("profile").width(176.0).selected_text(name).show_ui(ui, |ui| {
                    for p in self.snap.config.profiles.iter().filter(|p| p.id != tuning::WINDOWS) {
                        ui.selectable_value(&mut chosen, p.id, &p.name);
                    }
                });
                if chosen != id {
                    self.manual.id = Some(chosen);
                    self.manual.draft = None;
                }
                ui.menu_button("\u{2022}\u{2022}\u{2022}", |ui| {
                    if ui.button("New mode").clicked() {
                        self.send(Command::AddManual);
                        ui.close();
                    }
                    if ui.add_enabled(own, egui::Button::new("Remove this mode")).clicked() {
                        self.question = Some(Question::RemoveManual(id));
                        ui.close();
                    }
                });
            });
        });
    }

    pub(super) fn manual_mode(&mut self, ui: &mut Ui) {
        let id = self.manual_id();
        self.manual.id = Some(id);
        let Some(saved) = self.profile(id).cloned() else { return };
        if self.manual.draft.as_ref().is_some_and(|d| d.id != id) {
            self.manual.draft = None;
        }
        let mut edit = self.manual.draft.clone().unwrap_or_else(|| saved.clone());

        let (note, _) = ui.allocate_exact_size(vec2(ui.available_width(), 48.0), Sense::hover());
        let p = ui.painter();
        p.rect(note, 0.0, Color32::from_rgb(28, 14, 15), Stroke::new(1.0, Color32::from_rgb(120, 22, 30)), StrokeKind::Inside);
        let about = "Apply switches to this mode with these settings. Save keeps them, and uses them at once if this mode is already on.\nAnything you do not change stays at ASUS's own value for the mode this one is based on.";
        let galley = p.layout(about.into(), font(12.5), TEXT, note.width() - 190.0);
        p.galley(pos2(note.left() + 18.0, note.center().y - galley.size().y / 2.0), galley, TEXT);
        let plugged = self.snap.battery.plugged_in;
        icons::draw(p, pos2(note.right() - 118.0, note.center().y), 22.0, if plugged { Icon::Plug } else { Icon::Battery }, TEXT);
        text(p, pos2(note.right() - 98.0, note.center().y), Align2::LEFT_CENTER, if plugged { "Plugged-in" } else { "On battery" }, font(12.5), TEXT);
        ui.add_space(10.0);

        self.fan_charts(ui, &mut edit);
        ui.spacing_mut().item_spacing.x = 26.0;
        ui.columns(3, |columns| {
            for (i, ui) in columns.iter_mut().enumerate() {
                ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
                ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| match i {
                    0 => self.processor(ui, &mut edit),
                    1 => self.graphics(ui, &mut edit),
                    _ => self.system_side(ui, &mut edit),
                });
            }
        });

        if edit != saved {
            self.manual.draft = Some(edit.clone());
        } else {
            self.manual.draft = None;
        }
        let changed = self.manual.draft.is_some();
        ui.add_space(4.0);
        let (foot, _) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::hover());
        let place = |x: f32, w: f32| Rect::from_min_size(pos2(x, foot.top() + 4.0), vec2(w, 26.0));
        if button_at(ui, place(foot.left(), 150.0), "Reset to default").clicked() {
            edit.tuning = Default::default();
            self.manual.draft = (edit != saved).then_some(edit.clone());
        }
        within(ui, Rect::from_min_max(pos2(foot.right() - 340.0, foot.top()), foot.max), |ui| {
            ui.add_enabled_ui(changed, |ui| {
                if button_at(ui, place(foot.right() - 330.0, 100.0), "Undo").clicked() {
                    self.manual.draft = None;
                }
                if button_at(ui, place(foot.right() - 215.0, 100.0), "Save").clicked() {
                    self.send(Command::SaveProfile(edit.clone()));
                }
            });
            if main_button_at(ui, place(foot.right() - 100.0, 100.0), "Apply").clicked() {
                if changed {
                    self.send(Command::SaveProfile(edit.clone()));
                }
                self.send(Command::SetMode(id));
            }
        });
    }

    fn processor(&self, ui: &mut Ui, edit: &mut Profile) {
        section(ui, "CPU");
        let (limit, power) = (self.snap.limits, self.snap.power);
        if !power.cpu {
            return muted(ui, "This laptop does not allow processor power limits.");
        }
        let t = &mut edit.tuning;
        let mut own = t.cpu.is_some();
        if check(ui, "Set my own processor power limits", own, RED) {
            own = !own;
            t.cpu = own.then_some([65, 90, 100]);
            *t = t.made_safe(&limit);
        }
        let usual = [65.min(limit.sustained), 90.min(limit.boosted), 100.min(limit.boosted)];
        let mut limits = t.cpu.unwrap_or(usual).map(i32::from);
        ui.add_enabled_ui(own, |ui| {
            let range = |r: std::ops::RangeInclusive<u8>| *r.start() as i32..=*r.end() as i32;
            let watts = |v| format!("{v} W");
            // Laptops with only AMD parts limit the processor, and the processor and GPU together.
            let names = if power.shared { ["CPU power", "CPU and GPU together"] } else { ["SPL (sustained power)", "SPPT (up to 2 minutes)"] };
            slider(ui, names[0], &mut limits[0], range(limit.sustained()), 1, watts);
            slider(ui, names[1], &mut limits[1], range(limit.boosted()), 1, watts);
            if power.fast {
                slider(ui, "FPPT (up to 10 seconds)", &mut limits[2], range(limit.boosted()), 1, watts);
            }
        });
        if own {
            // A longer limit may never exceed a shorter one.
            let before = t.cpu.unwrap_or_default().map(i32::from);
            if limits[2] != before[2] {
                limits[1] = limits[1].min(limits[2]);
                limits[0] = limits[0].min(limits[1]);
            } else if limits[1] != before[1] {
                limits[0] = limits[0].min(limits[1]);
            }
            t.cpu = Some(limits.map(|v| v as u8));
            *t = t.made_safe(&limit);
        }
        muted(ui, "Off means ASUS's own limits. The laptop does not report them, so these ranges are cautious.");
    }

    fn graphics(&self, ui: &mut Ui, edit: &mut Profile) {
        section(ui, "GPU");
        let t = &mut edit.tuning;
        let own = |ui: &mut Ui, name: &str, value: &mut Option<u8>, range: &std::ops::RangeInclusive<u8>, unit: &str| {
            let mut v = value.unwrap_or(*range.end()) as i32;
            let top = ui.cursor().min;
            if check(ui, &format!("Set my own {name}"), value.is_some(), RED) {
                *value = if value.is_some() { None } else { Some(*range.end()) };
            }
            let shown = value.map_or("ASUS's own".into(), |v| format!("{v} {unit}"));
            text(ui.painter(), pos2(ui.max_rect().right() - 5.0, top.y + 12.0), Align2::RIGHT_CENTER, shown, font(12.5), SOFT);
            ui.add_enabled_ui(value.is_some(), |ui| bare_slider(ui, name, &mut v, *range.start() as i32..=*range.end() as i32));
            if value.is_some() {
                *value = Some(v as u8);
            }
        };
        if self.snap.gpu_boost {
            own(ui, "Dynamic Boost", &mut t.gpu_boost, &self.snap.limits.gpu_boost(), "W");
        }
        if self.snap.gpu_temp_target {
            own(ui, "thermal target", &mut t.gpu_temp, &tuning::GPU_TEMP, "\u{b0}C");
        }
        if self.snap.gpu.as_ref().is_some_and(|g| !g.nvidia) {
            return muted(ui, "Clock offsets need an NVIDIA GPU.");
        }
        let plus = |v: i32| format!("{v:+} MHz");
        slider(ui, "Base Clock Offset", &mut t.core_offset, tuning::CORE_OFFSET, 5, plus);
        slider(ui, "Memory Clock Offset", &mut t.memory_offset, tuning::MEMORY_OFFSET, 10, plus);
        muted(ui, "High offsets can crash games. Windows asks for approval, and a restart clears them.");
    }

    /// Name and Windows settings.
    fn system_side(&self, ui: &mut Ui, edit: &mut Profile) {
        section(ui, "System");
        if edit.is_manual() {
            field(ui, "Name", |ui, width| ui.add(TextEdit::singleline(&mut edit.name).desired_width(width).char_limit(24)));
            field(ui, "Based on", |ui, width| {
                ComboBox::from_id_salt("base").width(width).selected_text(edit.base.name()).show_ui(ui, |ui| {
                    for m in Mode::ALL {
                        ui.selectable_value(&mut edit.base, m, m.name());
                    }
                });
            });
        }
        let t = &mut edit.tuning;
        choice(ui, "Power mode", &mut t.power_mode, "Match this mode", &PowerMode::ALL.map(|m| (m, m.name())));
        let boosts: Vec<(u32, &str)> = BOOST_NAMES.iter().enumerate().map(|(i, n)| (i as u32, *n)).collect();
        choice(ui, "CPU boost", &mut t.cpu_boost, "Leave as it is", &boosts);
        ui.add_space(4.0);
        if let Some(now) = self.snap.cpu_boost.and_then(|b| BOOST_NAMES.get(b as usize)) {
            muted(ui, format!("CPU boost is now: {now}. Disabled lowers heat and noise a lot, and speed a little."));
        }
    }

    /// The curve of every fan, side by side.
    fn fan_charts(&self, ui: &mut Ui, edit: &mut Profile) {
        const GAP: f32 = 18.0;
        let fans: Vec<Fan> = Fan::ALL.into_iter().filter(|f| self.snap.factory.contains_key(&(edit.base, *f))).collect();
        if fans.is_empty() {
            return muted(ui, "This laptop does not allow custom fan curves.");
        }
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 226.0), Sense::hover());
        let width = (area.width() + GAP) / fans.len() as f32 - GAP;
        for (i, fan) in fans.into_iter().enumerate() {
            let r = Rect::from_min_size(area.min + vec2(i as f32 * (width + GAP), 0.0), vec2(width, area.height()));
            ui.push_id(fan as usize, |ui| within(ui, r, |ui| self.fan_chart(ui, r, fan, edit)));
        }
        muted(ui, format!("Drag a point to change a curve. The red line is the temperature now. From {GUARD_FROM}\u{b0}C the shaded area is the lowest speed allowed, to guard against overheating."));
        ui.add_space(4.0);
    }

    fn fan_chart(&self, ui: &mut Ui, r: Rect, which: Fan, edit: &mut Profile) {
        let Some(factory) = self.snap.factory.get(&(edit.base, which)).copied() else { return };
        ui.painter().rect(r, 0.0, WELL, Stroke::new(1.0, LINE), StrokeKind::Inside);
        let name = ["CPU Fan", "GPU Fan", "3rd Fan"][which as usize];
        let rpm = self.snap.fans[which as usize];
        let y = r.top() + 20.0;
        fan(ui, pos2(r.left() + 20.0, y), 22.0, name, rpm);
        text(ui.painter(), pos2(r.left() + 37.0, y), Align2::LEFT_CENTER, name, bold(13.5), TEXT);
        let speed = rpm.map_or("No reading".into(), |v| format!("{v} RPM"));
        text(ui.painter(), pos2(r.left() + 95.0, y), Align2::LEFT_CENTER, speed, font(13.0), RED);
        let own = edit.tuning.curves[which as usize];
        ui.add_enabled_ui(own.is_some(), |ui| {
            if button_at(ui, Rect::from_min_size(pos2(r.right() - 98.0, y - 10.0), vec2(90.0, 20.0)), "Factory curve").clicked() {
                edit.tuning.curves[which as usize] = None;
            }
        });
        let floor = self.snap.factory.get(&(Mode::Silent, which)).copied();
        let temp = if which == Fan::Gpu { self.snap.gpu.as_ref().map(|g| g.temp as u16).filter(|t| *t > 0) } else { self.snap.cpu_temp };
        let plot = Rect::from_min_max(r.min + vec2(6.0, 36.0), r.max - vec2(6.0, 4.0));
        if let Some(next) = chart(ui, plot, name, own.unwrap_or(factory), floor, temp) {
            edit.tuning.curves[which as usize] = Some(next);
        }
    }
}
