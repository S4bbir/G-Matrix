use super::{App, Page, icons::{self, Icon}, motion, short_model, theme::*, widgets::*};
use eframe::egui::{self, Align2, Color32, Id, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, UiBuilder, Vec2, pos2, vec2};
use g_matrix::{aura::{Lights, is_built_in}, gpu::GpuMode, service::Command, tuning};

const GIB: f64 = 1024.0 * 1024.0 * 1024.0;

/// One reading with an optional blue to red bar.
struct Reading {
    name: &'static str,
    value: String,
    share: Option<f32>,
    /// Fans get a turning icon.
    rpm: Option<u32>,
}

fn laptop(p: &Painter, r: Rect, lit: impl Fn(f32) -> Color32) {
    let at = |x: f32, y: f32| pos2(r.left() + x * r.width(), r.top() + y * r.height());
    let line = Stroke::new(2.0, Color32::from_rgb(176, 176, 176));
    let thin = Stroke::new(1.0, Color32::from_rgb(96, 96, 96));
    let quad = |a: Pos2, b, c, d| Shape::convex_polygon(vec![a, b, c, d], WELL, line);
    p.add(quad(at(0.09, 0.0), at(0.91, 0.0), at(0.915, 0.78), at(0.085, 0.78)));
    let screen = [at(0.108, 0.045), at(0.892, 0.045), at(0.897, 0.735), at(0.103, 0.735)];
    p.add(Shape::closed_line(screen.to_vec(), thin));
    p.add(Shape::convex_polygon(vec![at(0.6, 0.045), at(0.892, 0.045), at(0.897, 0.735), at(0.33, 0.735)], Color32::from_rgb(30, 30, 30), Stroke::NONE));
    p.line_segment([at(0.45, 0.02), at(0.55, 0.02)], thin);
    p.add(quad(at(0.085, 0.78), at(0.915, 0.78), at(1.0, 0.955), at(0.0, 0.955)));
    p.add(quad(at(0.0, 0.955), at(1.0, 0.955), at(0.985, 1.0), at(0.015, 1.0)));
    for row in 0..4 {
        let y = 0.782 + row as f32 * 0.024;
        let inset = 0.125 - row as f32 * 0.012;
        let step = (1.0 - 2.0 * inset) / 16.0;
        for key in 0..16 {
            let x = inset + key as f32 * step;
            p.line_segment([at(x + step * 0.1, y + 0.018), at(x + step * 0.9, y + 0.018)], Stroke::new(2.5, lit((key as f32 + 0.5) / 16.0)));
        }
    }
    p.add(Shape::closed_line(vec![at(0.31, 0.898), at(0.69, 0.898), at(0.705, 0.945), at(0.295, 0.945)], thin));
}

/// ASUS's picture of the laptop with its lights off, and a map of where its light falls.
pub struct Photo {
    laptop: egui::TextureHandle,
    light: egui::TextureHandle,
}
impl Photo {
    const SIZE: Vec2 = vec2(1319.0, 1080.0);

    /// The picture shows the 2025 Strix G16, so other models keep the drawing.
    fn fits(model: &str) -> bool {
        model.contains("G614")
    }
    fn load(ctx: &egui::Context) -> Option<Self> {
        let read = |bytes: &[u8]| image::load_from_memory(bytes).ok();
        let laptop = read(include_bytes!("../../assets/laptop.png"))?.into_rgba8();
        let light = read(include_bytes!("../../assets/laptop-light.png"))?.into_luma8();
        let size = |w: u32, h: u32| [w as usize, h as usize];
        // Shown much smaller than it is, which needs mipmaps to stay smooth.
        let options = egui::TextureOptions { mipmap_mode: Some(egui::TextureFilter::Linear), ..egui::TextureOptions::LINEAR };
        let laptop = egui::ColorImage::from_rgba_unmultiplied(size(laptop.width(), laptop.height()), &laptop);
        let light = egui::ColorImage::from_gray(size(light.width(), light.height()), &light);
        Some(Self { laptop: ctx.load_texture("laptop", laptop, options), light: ctx.load_texture("laptop light", light, options) })
    }
    /// `lit` gives the color at 0 to 1 from the left of the keyboard or the light bar.
    fn draw(&self, p: &Painter, r: Rect, lit: impl Fn(f32) -> Color32) {
        p.image(self.laptop.id(), r, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
        // Top and bottom of the lit parts, and their left and right ends there, in pixels of the picture.
        let keyboard = [(702.0, 238.0, 1084.0), (858.0, 146.0, 1170.0)];
        let bar = [(872.0, 0.0, 1319.0), (1080.0, 0.0, 1319.0)];
        const COLUMNS: u32 = 48;
        let mut mesh = egui::Mesh::with_texture(self.light.id());
        for part in [keyboard, bar] {
            let first = mesh.vertices.len() as u32;
            for i in 0..=COLUMNS {
                // A little wider than the keys, for the glow around them. The light bar ends with the picture.
                let wider = if part[0].1 > 0.0 { 0.06 } else { 0.0 };
                let t = egui::lerp(-wider..=1.0 + wider, i as f32 / COLUMNS as f32);
                let [red, green, blue, _] = lit(t.clamp(0.0, 1.0)).to_array();
                for (y, left, right) in part {
                    let uv = vec2(egui::lerp(left..=right, t), y) / Self::SIZE;
                    // Without alpha the color is added to the picture, as light is.
                    let color = Color32::from_rgba_premultiplied(red, green, blue, 0);
                    mesh.vertices.push(egui::epaint::Vertex { pos: r.min + uv * r.size(), uv: uv.to_pos2(), color });
                }
                if i > 0 {
                    let n = first + i * 2;
                    mesh.add_triangle(n - 2, n - 1, n);
                    mesh.add_triangle(n - 1, n, n + 1);
                }
            }
        }
        p.add(Shape::mesh(mesh));
    }
}

impl App {
    pub(super) fn home(&mut self, ui: &mut Ui) {
        let all = ui.available_rect_before_wrap();
        let split = all.left() + (all.width() * 0.46).max(380.0);
        self.home_left(ui, Rect::from_min_max(all.min, pos2(split, all.bottom())));
        let right = Rect::from_min_max(pos2(split + 30.0, all.top()), all.max);
        let modes = Rect::from_min_max(pos2(right.left(), right.bottom() - 112.0), right.max);
        self.usage(ui, Rect::from_min_max(right.min, pos2(right.right(), modes.top() - 8.0)));
        self.modes(ui, modes);
    }

    fn home_left(&mut self, ui: &mut Ui, r: Rect) {
        let box_top = r.bottom() - 150.0;
        let button_top = box_top - 78.0;
        let names_top = button_top - 74.0;
        self.laptop_picture(ui, Rect::from_min_max(r.min + vec2(10.0, 14.0), pos2(r.right() - 10.0, names_top - 12.0)));
        let p = ui.painter();
        text(p, pos2(r.center().x, names_top + 8.0), Align2::CENTER_CENTER, short_model(&self.snap.model), wide(17.0), TEXT);
        let gpu = self.snap.gpu.as_ref().map_or(if self.snap.gpu_mode == Some(GpuMode::Eco) { "Dedicated GPU is off" } else { "" }, |g| g.name.as_str());
        text(p, pos2(r.center().x, names_top + 34.0), Align2::CENTER_CENTER, &self.snap.cpu.name, font(11.5), SOFT);
        text(p, pos2(r.center().x, names_top + 50.0), Align2::CENTER_CENTER, gpu, font(11.5), SOFT);
        let b = Rect::from_center_size(pos2(r.center().x, button_top + 18.0), vec2(246.0, 32.0));
        if button_at(ui, b, "System Settings").clicked() {
            self.page = Page::System;
        }

        let (has_keyboard, others) = self.parts();
        let count = others.len() + has_keyboard as usize;
        let area = Rect::from_min_max(pos2(r.left(), box_top), r.max);
        let p = ui.painter();
        stripes(p, area.left_top() + vec2(12.0, 0.0), RED);
        text(p, area.left_top() + vec2(44.0, 0.0), Align2::LEFT_CENTER, format!("Devices ({count})"), font(13.0), TEXT);
        let frame = Rect::from_min_max(area.min + vec2(0.0, 14.0), area.max);
        brackets(p, frame, 12.0, Stroke::new(1.0, SOFT));
        p.line_segment([frame.left_top(), frame.right_top()], Stroke::new(1.0, LINE));
        p.line_segment([frame.left_bottom(), frame.right_bottom()], Stroke::new(1.0, LINE));
        let all = Rect::from_min_size(pos2(area.right() - 76.0, area.top() - 11.0), vec2(70.0, 22.0));
        let response = ui.interact(all, Id::unique("view all"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
        text(ui.painter(), all.center(), Align2::CENTER_CENTER, "View All", font(12.5), mix(SOFT, TEXT, motion::heat(ui, &response)));
        if response.clicked() {
            self.page = Page::Devices;
        }
        let mut x = frame.left() + 16.0;
        if has_keyboard {
            let place = Rect::from_min_max(pos2(x, frame.top() + 10.0), pos2(x + 204.0, frame.bottom() - 6.0));
            let response = ui.interact(place, Id::unique("home keyboard"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Laptop keyboard"));
            let hot = motion::heat(ui, &response);
            let (zones, level) = self.keyboard_light(ui.ctx());
            let board = Rect::from_min_max(place.min, place.max - vec2(0.0, 18.0));
            keyboard(ui.painter(), board, &zones, level);
            text(ui.painter(), pos2(place.center().x, place.bottom() - 9.0), Align2::CENTER_CENTER, "Laptop keyboard", font(11.5), mix(SOFT, TEXT, hot));
            if response.clicked() {
                (self.page, self.tab) = (Page::System, super::device::Tab::Lighting);
            }
            x = place.right() + 16.0;
        }
        for (_, name) in &others {
            if x + 104.0 > frame.right() {
                break;
            }
            let c = pos2(x + 52.0, frame.center().y);
            icons::draw(ui.painter(), c - vec2(0.0, 12.0), 48.0, super::pages::device_icon(name), SOFT);
            short(ui.painter(), pos2(c.x, frame.bottom() - 15.0), Align2::CENTER_CENTER, &super::pages::device_name(name), font(11.5), SOFT, 100.0);
            x += 110.0;
        }
        if others.is_empty() && x + 150.0 < frame.right() {
            let middle = (x + frame.right()) / 2.0;
            centered(ui.painter(), pos2(middle, frame.center().y - 16.0), "Other ASUS devices show up here when you connect them.", font(11.5), MUTED, frame.right() - x - 24.0, 3);
        }
    }

    /// Whether the laptop has a keyboard to show, and the ASUS devices connected to it.
    pub(super) fn parts(&self) -> (bool, Vec<(u16, String)>) {
        let (own, others): (Vec<_>, Vec<_>) = self.snap.devices.iter().cloned().partition(|(product, name)| is_built_in(*product, name));
        (!own.is_empty() || self.snap.lights != Lights::None, others)
    }

    /// The colors and brightness the keyboard has now.
    pub(super) fn keyboard_light(&self, ctx: &egui::Context) -> ([[u8; 3]; 4], f32) {
        if self.snap.lights == Lights::None {
            return ([[0; 3]; 4], 0.0);
        }
        let light = self.snap.config.lighting;
        (self.preview_colors(ctx, light), [0.0, 0.5, 0.75, 1.0][light.brightness.min(3) as usize])
    }

    /// Draws the laptop with the light it has now, as large as fits in `room`.
    pub(super) fn laptop_picture(&mut self, ui: &Ui, room: Rect) {
        if self.photo.is_none() && Photo::fits(&self.snap.model) {
            self.photo = Photo::load(ui.ctx());
        }
        let (zones, level) = self.keyboard_light(ui.ctx());
        if let Some(photo) = &self.photo {
            let k = (room.size() / Photo::SIZE).min_elem().min(400.0 / Photo::SIZE.x);
            photo.draw(ui.painter(), Rect::from_center_size(room.center(), Photo::SIZE * k), |x| zone_color(&zones, x).gamma_multiply(level));
        } else {
            let height = (room.height() - 20.0).min(room.width() / 1.42).clamp(60.0, 260.0);
            laptop(ui.painter(), Rect::from_center_size(room.center(), vec2(height * 1.42, height)), |x| mix(TRACK, zone_color(&zones, x), level * 0.85));
        }
    }

    fn usage(&self, ui: &mut Ui, r: Rect) {
        let s = &self.snap;
        let p = ui.painter();
        stripes(p, r.left_top() + vec2(10.0, 0.0), RED);
        text(p, r.left_top() + vec2(43.0, 0.0), Align2::LEFT_CENTER, "System Usage", bold(13.5), TEXT);
        let line = |name, value: String| Reading { name, value, share: None, rpm: None };
        let bar = |name, value: String, share: f32| Reading { name, value, share: Some(share), rpm: None };
        let gpu = match &s.gpu {
            Some(g) if !g.nvidia => {
                let heat = (g.temp > 0).then(|| line("Temperature", format!("{} \u{b0}C", g.temp)));
                [bar("Usage", format!("{} %", g.load), g.load as f32 / 100.0)].into_iter().chain(heat).collect()
            }
            Some(g) => vec![
                bar("Frequency", format!("{} MHz", g.mhz), g.mhz as f32 / 3200.0),
                bar("Usage", format!("{} %", g.load), g.load as f32 / 100.0),
                line("Memory Frequency", format!("{} MHz", g.memory_mhz)),
                line("Temperature", format!("{} \u{b0}C", g.temp)),
                line("Power", format!("{:.0} W", g.watts)),
                line("Video Memory", format!("{:.1} / {:.1} GB", g.memory_used as f64 / GIB, g.memory_total as f64 / GIB)),
            ],
            None => vec![line("State", if s.gpu_mode == Some(GpuMode::Eco) { "Off (Eco Mode)".into() } else { "No reading".into() })],
        };
        let cpu = vec![
            bar("Frequency", format!("{} MHz", s.cpu.mhz), s.cpu.mhz as f32 / 5500.0),
            bar("Usage", format!("{:.0} %", s.cpu.load), s.cpu.load / 100.0),
            line("Temperature", s.cpu_temp.map_or("--".into(), |t| format!("{t} \u{b0}C"))),
            line("Threads", s.cpu.threads.to_string()),
        ];
        let rpm = |v: Option<u32>| v.map_or("--".into(), |v| format!("{v} RPM"));
        let mut fan = vec![];
        for (i, (name, v)) in ["CPU Fan", "GPU Fan", "3rd Fan"].into_iter().zip(s.fans).enumerate() {
            // Not every laptop has a third fan.
            if i < 2 || v.is_some() {
                fan.push(Reading { rpm: v.or(Some(0)), ..bar(name, rpm(v), v.unwrap_or(0) as f32 / 7000.0) });
            }
        }
        let of = |a: u64, b: u64| (format!("{:.1} / {:.1} GB", a as f64 / GIB, b as f64 / GIB), a as f32 / b.max(1) as f32);
        let (disk, ram) = (of(s.cpu.disk_used, s.cpu.disk_total), of(s.cpu.memory_used, s.cpu.memory_total));
        let mut memory = vec![bar("Storage", disk.0, disk.1), bar("RAM", ram.0, ram.1)];
        if let Some(percent) = s.battery.percent {
            memory.push(line("Battery", format!("{percent} %")));
            let flow = match (s.battery.plugged_in, s.battery.watts) {
                (true, w) if w > 0.5 => format!("Charging, {w:.0} W"),
                (true, _) => "Plugged in".into(),
                (false, w) => format!("On battery, {:.0} W", w.abs()),
            };
            memory.push(line("Power", flow));
        }
        let half = vec2((r.width() - 44.0) / 2.0, (r.height() - 24.0) / 2.0);
        for (i, (name, lines)) in [("GPU", gpu), ("CPU", cpu), ("Fan", fan), ("Memory", memory)].into_iter().enumerate() {
            let at = r.min + vec2((i % 2) as f32 * (half.x + 44.0), 22.0 + (i / 2) as f32 * half.y);
            quarter(ui, Rect::from_min_size(at, half), name, &lines);
        }
    }

    fn modes(&mut self, ui: &mut Ui, r: Rect) {
        let p = ui.painter();
        stripes(p, r.left_top() + vec2(10.0, 8.0), RED);
        text(p, r.left_top() + vec2(43.0, 8.0), Align2::LEFT_CENTER, "Operating Mode", bold(13.5), TEXT);
        let edit = Rect::from_min_size(pos2(r.right() - 126.0, r.top() - 4.0), vec2(126.0, 24.0));
        if button_at(ui, edit, "Edit Manual Mode").clicked() {
            self.page = Page::Manual;
        }
        let active = self.snap.active();
        let manual = active.filter(|id| *id >= tuning::FIRST_MANUAL);
        let manual = manual.or(self.manual.id).filter(|id| self.profile(*id).is_some_and(|p| p.is_manual()));
        let manual = manual.or(self.snap.config.manuals().next().map(|p| p.id)).unwrap_or(tuning::FIRST_MANUAL);
        let items = [
            (tuning::WINDOWS, "Windows\u{ae}", Icon::Windows),
            (tuning::SILENT, "Silent", Icon::Silent),
            (tuning::PERFORMANCE, "Performance", Icon::Performance),
            (tuning::TURBO, "Turbo", Icon::Turbo),
            (manual, "Manual", Icon::Manual),
        ];
        let width = r.width() / 5.0;
        let strip = Rect::from_min_max(pos2(r.left(), r.top() + 34.0), r.max);
        ui.painter().line_segment([strip.left_bottom(), strip.right_bottom()], Stroke::new(1.0, LINE));
        if let Some(at) = items.iter().position(|(id, ..)| active == Some(*id)) {
            let x = motion::glide(ui.ctx(), Id::unique("mode mark"), at as f32, 14.0, 0.003) * width;
            let mark = Rect::from_min_size(strip.min + vec2(x, 0.0), vec2(width, strip.height()));
            let clear = DEEP_RED.gamma_multiply(0.0);
            down(ui.painter(), mark.with_min_y(mark.center().y - 10.0), clear, Color32::from_rgb(116, 20, 29));
            ui.painter().line_segment([mark.left_bottom(), mark.right_bottom()], Stroke::new(2.5, RED));
        }
        for (i, (id, name, icon)) in items.into_iter().enumerate() {
            let cell = Rect::from_min_size(pos2(r.left() + i as f32 * width, r.top() + 34.0), vec2(width, r.height() - 34.0));
            let response = ui.interact(cell, Id::unique(("mode", name)), Sense::click());
            let on = active == Some(id);
            let (hot, push) = (motion::heat(ui, &response), motion::press(ui, &response));
            let chosen = motion::ease(ui.ctx(), response.id.with("on"), on);
            let p = ui.painter();
            if !on && hot > 0.0 {
                down(p, cell.with_min_y(cell.center().y - 4.0), Color32::TRANSPARENT, Color32::from_rgb(62, 30, 33).gamma_multiply(hot));
            }
            let ink = mix(SOFT, TEXT, hot.max(chosen));
            let size = 1.0 + hot * 0.1 + chosen * 0.08 - push * 0.15;
            icons::draw_scaled(p, cell.center_top() + vec2(0.0, 19.0 - 2.0 * hot), 25.0, size, icon, ink);
            let at = cell.center_top() + vec2(0.0, 48.0);
            text(p, at, Align2::CENTER_CENTER, name, if on { bold(13.0) } else { font(13.0) }, ink);
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, name));
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.send(Command::SetMode(id));
            }
        }
        if active.is_none() && self.snap.mode_supported {
            let at = pos2(r.left() + 160.0, r.top() + 8.0);
            text(ui.painter(), at, Align2::LEFT_CENTER, "Choose a mode", font(12.0), MUTED);
        }
    }
}

fn quarter(ui: &Ui, r: Rect, name: &str, lines: &[Reading]) {
    let p = ui.painter();
    text(p, r.left_top() + vec2(0.0, 16.0), Align2::LEFT_CENTER, name, font(23.0), TEXT);
    stripes(p, r.right_top() + vec2(-28.0, 18.0), Color32::from_rgb(78, 78, 78));
    let mut y = r.top() + 45.0;
    for l in lines {
        if y > r.bottom() - 8.0 {
            break;
        }
        let mut left = r.left();
        if l.rpm.is_some() {
            fan(ui, pos2(left + 8.0, y), 16.0, l.name, l.rpm);
            left += 22.0;
        }
        text(p, pos2(left, y), Align2::LEFT_CENTER, l.name, font(12.0), SOFT);
        text(p, pos2(r.right(), y), Align2::RIGHT_CENTER, &l.value, font(12.0), SOFT);
        if let Some(share) = l.share {
            let share = motion::drift(ui.ctx(), Id::unique(("bar", name, l.name)), share.clamp(0.0, 1.0));
            let track = Rect::from_min_size(pos2(r.left(), y + 9.5), vec2(r.width(), 2.5));
            p.rect_filled(track, 0.0, TRACK);
            across(p, Rect::from_min_size(track.min, vec2(track.width() * share, 2.5)), BLUE, RED);
            y += 32.0;
        } else {
            y += 17.0;
        }
    }
    while y < r.bottom() - 14.0 {
        text(p, pos2(r.left(), y), Align2::LEFT_CENTER, "--", font(12.0), LINE);
        text(p, pos2(r.right(), y), Align2::RIGHT_CENTER, "- -", font(12.0), LINE);
        y += 17.0;
    }
}

/// Lets a page place widgets in a fixed area, without moving what comes after it.
pub fn within<R>(ui: &mut Ui, r: Rect, add: impl FnOnce(&mut Ui) -> R) -> R {
    add(&mut ui.new_child(UiBuilder::new().max_rect(r)))
}
