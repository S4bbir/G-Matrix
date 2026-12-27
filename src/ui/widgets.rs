use super::{icons::{self, Icon}, motion::{self, ease, glide, heat, press, put, reveal}, theme::*};
use eframe::egui::{
    self, Align2, Color32, FontId, Mesh, Painter, Pos2, Rect, Response, Role, Sense, Shape, Stroke, StrokeKind, Ui, UiBuilder,
    WidgetInfo, epaint::PathShape, pos2, vec2,
};
use std::ops::RangeInclusive;

pub fn text(p: &Painter, at: Pos2, anchor: Align2, s: impl ToString, font: FontId, color: Color32) -> Rect {
    p.text(at, anchor, s, font, color)
}

/// Text on one line, shortened with an ellipsis when it does not fit.
pub fn short(p: &Painter, at: Pos2, anchor: Align2, s: &str, font: FontId, color: Color32, width: f32) {
    let mut job = egui::text::LayoutJob::simple_singleline(s.into(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width);
    let galley = p.layout_job(job);
    p.galley(anchor.anchor_size(at, galley.size()).min, galley, color);
}

/// Wrapped, centered text; returns its height.
pub fn centered(p: &Painter, top: Pos2, s: &str, font: FontId, color: Color32, width: f32, rows: usize) -> f32 {
    let mut job = egui::text::LayoutJob::simple(s.into(), font, color, width);
    job.halign = egui::Align::Center;
    job.wrap.max_rows = rows;
    let galley = p.layout_job(job);
    let height = galley.size().y;
    p.galley(top, galley, color);
    height
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t)
}

/// A rectangle with a color in each corner.
pub fn shade(r: Rect, [tl, tr, br, bl]: [Color32; 4]) -> Shape {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(r.left_top(), tl);
    mesh.colored_vertex(r.right_top(), tr);
    mesh.colored_vertex(r.right_bottom(), br);
    mesh.colored_vertex(r.left_bottom(), bl);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    Shape::mesh(mesh)
}
pub fn gradient(p: &Painter, r: Rect, colors: [Color32; 4]) {
    p.add(shade(r, colors));
}
pub fn across(p: &Painter, r: Rect, from: Color32, to: Color32) {
    gradient(p, r, [from, to, to, from]);
}
pub fn down(p: &Painter, r: Rect, from: Color32, to: Color32) {
    gradient(p, r, [from, from, to, to]);
}

/// The dim light in the lower right corner of every page.
pub fn glow(p: &Painter, r: Rect) {
    let (center, radius) = (r.right_bottom() + vec2(20.0, 20.0), 520.0);
    let mut mesh = Mesh::default();
    mesh.colored_vertex(center, tone(44, 15, 17));
    for i in 0..=24 {
        let a = std::f32::consts::PI * (1.0 + i as f32 / 48.0);
        mesh.colored_vertex(center + radius * vec2(a.cos(), a.sin()), BACK);
        if i > 0 {
            mesh.add_triangle(0, i, i + 1);
        }
    }
    p.with_clip_rect(r).add(Shape::mesh(mesh));
}

fn cut(r: Rect, by: f32) -> Vec<Pos2> {
    vec![r.left_top(), r.right_top() - vec2(by, 0.0), r.right_top() + vec2(0.0, by), r.right_bottom(), r.left_bottom()]
}
/// A panel with its upper right corner cut off.
pub fn plate(p: &Painter, r: Rect, fill: Color32, stroke: Stroke) {
    p.add(Shape::Path(PathShape::convex_polygon(cut(r, 18.0), fill, stroke)));
}

/// A small shape with two opposite corners cut off.
pub fn tag(p: &Painter, r: Rect, fill: Color32, stroke: Stroke) {
    let by = 8.0;
    let mut around = cut(r, by);
    around.splice(4.., [r.left_bottom() + vec2(by, 0.0), r.left_bottom() - vec2(0.0, by)]);
    p.add(Shape::Path(PathShape::convex_polygon(around, fill, stroke)));
}

/// The striped mark in front of a section title.
pub fn stripes(p: &Painter, at: Pos2, color: Color32) {
    for i in 0..5 {
        let x = at.x + i as f32 * 5.0;
        let quad = vec![pos2(x, at.y - 4.0), pos2(x + 3.2, at.y - 4.0), pos2(x + 7.2, at.y + 4.0), pos2(x + 4.0, at.y + 4.0)];
        p.add(Shape::convex_polygon(quad, color, Stroke::NONE));
    }
}
pub fn section(ui: &mut Ui, name: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
    section_at(ui, r.min, name);
}
pub fn section_at(ui: &Ui, at: Pos2, name: &str) {
    let left = at + vec2(0.0, 13.0);
    stripes(ui.painter(), left, accent());
    text(ui.painter(), left + vec2(34.0, 0.0), Align2::LEFT_CENTER, name, bold(13.5), TEXT);
}

pub fn muted(ui: &mut Ui, s: impl Into<String>) {
    ui.label(egui::RichText::new(s).color(MUTED).size(12.5));
}

fn finish(ui: &Ui, response: Response, role: Role, on: bool, name: &str, ring: Rect) -> Response {
    let enabled = ui.is_enabled();
    response.widget_info(|| WidgetInfo::selected(role, enabled, on, name));
    if response.has_focus() {
        ui.painter().rect_stroke(ring.expand(2.0), 0.0, Stroke::new(1.5, TEXT), StrokeKind::Outside);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn brackets(p: &Painter, r: Rect, len: f32, stroke: Stroke) {
    for (corner, dx, dy) in [
        (r.left_top(), 1.0, 1.0),
        (r.right_top(), -1.0, 1.0),
        (r.left_bottom(), 1.0, -1.0),
        (r.right_bottom(), -1.0, -1.0),
    ] {
        p.line_segment([corner, corner + vec2(len * dx, 0.0)], stroke);
        p.line_segment([corner, corner + vec2(0.0, len * dy)], stroke);
    }
}

pub fn button_at(ui: &mut Ui, r: Rect, name: &str) -> Response {
    press_button(ui, r, None, name, false)
}
/// The colored button for the main action of a page or question.
pub fn main_button_at(ui: &mut Ui, r: Rect, name: &str) -> Response {
    press_button(ui, r, None, name, true)
}
/// A button with a picture before its name.
pub fn icon_button(ui: &mut Ui, icon: Icon, name: &str, main: bool) -> Response {
    let mut r = button_space(ui, name, 22.0);
    r.set_height(28.0);
    press_button(ui, r, Some(icon), name, main)
}
/// A button with only a picture; `name` is for screen readers and the tip.
pub fn picture_button(ui: &mut Ui, r: Rect, icon: Icon, name: &str) -> Response {
    let response = ui.interact(r, ui.scope_id().with(("picture", name, r.min.x as i32, r.min.y as i32)), Sense::click());
    let (hot, down_by) = (heat(ui, &response), press(ui, &response));
    let p = ui.painter();
    p.rect(r, 0.0, deep().gamma_multiply(hot), Stroke::new(1.0, accent().gamma_multiply(hot)), StrokeKind::Inside);
    icons::draw_scaled(p, r.center(), 15.0, 1.0 + hot * 0.1 - down_by * 0.15, icon, mix(SOFT, TEXT, hot));
    finish(ui, response, Role::Button, false, name, r).on_hover_text(name)
}
fn press_button(ui: &mut Ui, all: Rect, icon: Option<Icon>, name: &str, main: bool) -> Response {
    let response = ui.interact(all, ui.scope_id().with(("button", name, all.min.x as i32, all.min.y as i32)), Sense::click());
    let enabled = ui.is_enabled();
    let (hot, down_by) = (heat(ui, &response), press(ui, &response));
    let r = all.shrink(down_by * 1.2);
    let p = ui.painter();
    let (cold, warm, base) = if main && enabled {
        (tone(176, 18, 32), tone(232, 26, 44), tone(96, 12, 20))
    } else {
        (Color32::from_rgb(48, 48, 48), tone(92, 26, 32), Color32::from_rgb(20, 20, 20))
    };
    let dark = 1.0 - down_by * 0.3;
    down(p, r, mix(cold, warm, hot).gamma_multiply(if enabled { dark } else { 0.5 }), mix(base, deep(), hot * 0.6));
    if hot > 0.02 && hot < 0.98 {
        // A light passes over the button as it lights up.
        let x = egui::lerp(r.left() - 30.0..=r.right() + 10.0, hot);
        let light = Color32::WHITE.gamma_multiply(0.16 * (hot * std::f32::consts::PI).sin());
        let band = vec![pos2(x + 12.0, r.top()), pos2(x + 30.0, r.top()), pos2(x + 18.0, r.bottom()), pos2(x, r.bottom())];
        p.with_clip_rect(r.intersect(p.clip_rect())).add(Shape::convex_polygon(band, light, Stroke::NONE));
    }
    let edge = if !enabled { LINE } else if main { mix(tone(255, 110, 120), TEXT, hot) } else { mix(SOFT, TEXT, hot) };
    p.rect_stroke(r, 0.0, Stroke::new(1.0, edge.gamma_multiply(0.4)), StrokeKind::Inside);
    // The corner marks grow until they meet.
    let reach = |side: f32| egui::lerp(7.0..=side / 2.0, hot);
    let (frame, stroke) = (r.shrink(0.5), Stroke::new(1.5, edge));
    for (corner, dx, dy) in [(frame.left_top(), 1.0, 1.0), (frame.right_top(), -1.0, 1.0), (frame.left_bottom(), 1.0, -1.0), (frame.right_bottom(), -1.0, -1.0)] {
        p.line_segment([corner, corner + vec2(reach(frame.width()) * dx, 0.0)], stroke);
        p.line_segment([corner, corner + vec2(0.0, reach(frame.height()) * dy)], stroke);
    }
    let ink = if !enabled { MUTED.gamma_multiply(0.6) } else if main { on_accent() } else { TEXT };
    let shift = if icon.is_some() { 11.0 } else { 0.0 };
    let words = text(p, r.center() + vec2(shift, 0.0), Align2::CENTER_CENTER, name, font(13.0), ink);
    if let Some(icon) = icon {
        icons::draw(p, pos2(words.left() - 14.0, r.center().y), 14.0, icon, ink);
    }
    finish(ui, response, Role::Button, false, name, all)
}
fn button_space(ui: &mut Ui, name: &str, extra: f32) -> Rect {
    let width = ui.painter().layout_no_wrap(name.into(), font(13.0), TEXT).size().x + 34.0 + extra;
    ui.allocate_exact_size(vec2(width.max(92.0), 28.0), Sense::hover()).0
}
/// A small shape filled with a color to choose.
pub fn swatch(ui: &mut Ui, name: &str, color: Color32, on: bool) -> bool {
    let (r, response) = ui.allocate_exact_size(vec2(26.0, 26.0), Sense::click());
    let (hot, push) = (heat(ui, &response), press(ui, &response));
    let on_now = ease(ui.ctx(), response.id.with("on"), on);
    let p = ui.painter();
    let edge = mix(mix(TRACK, SOFT, hot), TEXT, on_now);
    tag(p, r, WELL, Stroke::new(1.0 + 0.5 * on_now, edge));
    tag(p, r.shrink(4.0 - hot + push), color, Stroke::NONE);
    finish(ui, response.on_hover_text(name), Role::RadioButton, on, name, r).clicked()
}
pub fn button(ui: &mut Ui, name: &str) -> Response {
    let r = button_space(ui, name, 0.0);
    button_at(ui, r, name)
}
pub fn main_button(ui: &mut Ui, name: &str) -> Response {
    let r = button_space(ui, name, 0.0);
    main_button_at(ui, r, name)
}

/// The ON/OFF switch.
pub fn toggle_at(ui: &mut Ui, right_center: Pos2, name: &str, on: bool) -> bool {
    let r = Rect::from_min_size(right_center - vec2(42.0, 8.0), vec2(42.0, 16.0));
    let response = ui.interact(r.expand(6.0), ui.scope_id().with(("toggle", name)), Sense::click());
    let (t, hot) = (ease(ui.ctx(), response.id.with("on"), on), heat(ui, &response));
    let p = ui.painter();
    let ink = if ui.is_enabled() { TEXT } else { MUTED };
    p.rect(r, 0.0, mix(WELL, ink, t), Stroke::new(1.0, ink), StrokeKind::Inside);
    if hot > 0.0 {
        p.rect_stroke(r.expand(2.0), 0.0, Stroke::new(1.0, accent().gamma_multiply(hot * 0.8)), StrokeKind::Outside);
    }
    let knob = egui::lerp(r.left() + 2.0..=r.right() - 15.0, t);
    p.rect_filled(Rect::from_min_size(pos2(knob, r.top() + 2.0), vec2(13.0, 12.0)), 0.0, mix(ink, WELL, t));
    // The two words cross over while the knob passes.
    let word = |x, s, show: f32, color: Color32| {
        if show > 0.0 {
            text(p, pos2(x, r.center().y), Align2::CENTER_CENTER, s, font(10.0), color.gamma_multiply(show));
        }
    };
    word(r.left() + 14.0, "ON", t * 2.0 - 1.0, WELL);
    word(r.right() - 14.0, "OFF", 1.0 - t * 2.0, ink);
    finish(ui, response, Role::Switch, on, name, r).clicked()
}

/// One full-width settings row; `add` draws the control inside the right part.
pub fn row<R>(ui: &mut Ui, name: &str, about: &str, control: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), if about.is_empty() { 42.0 } else { 54.0 }), Sense::hover());
    let over = ui.rect_contains_pointer(r);
    let hot = ease(ui.ctx(), ui.scope_id().with(("row", name)), over);
    let p = ui.painter();
    plate(p, r, mix(CARD, Color32::from_rgb(36, 36, 36), hot), Stroke::NONE);
    p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, LINE));
    let width = r.width() - control - 50.0;
    let y = if about.is_empty() { r.center().y } else { r.top() + 18.0 };
    short(p, pos2(r.left() + 20.0, y), Align2::LEFT_CENTER, name, bold(13.0), TEXT, width);
    short(p, pos2(r.left() + 20.0, r.top() + 37.0), Align2::LEFT_CENTER, about, font(12.0), MUTED, width);
    let area = Rect::from_min_max(pos2(r.right() - control - 20.0, r.top()), pos2(r.right() - 20.0, r.bottom()));
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    ui.push_id(name, |ui| ui.scope_builder(UiBuilder::new().max_rect(area).layout(layout), add).inner).inner
}
pub fn toggle_row(ui: &mut Ui, name: &str, about: &str, on: bool) -> bool {
    row(ui, name, about, 44.0, |ui| toggle_at(ui, ui.max_rect().right_center(), name, on))
}

/// A slider with a bar from the theme color to white and a pointed handle. Works with the arrow keys too.
pub fn slider(ui: &mut Ui, name: &str, value: &mut i32, range: RangeInclusive<i32>, step: i32, show: impl Fn(i32) -> String) -> Response {
    slide(ui, name, value, range, step, show, false, true)
}
/// Only the bar; its name and value are shown elsewhere.
pub fn bare_slider(ui: &mut Ui, name: &str, value: &mut i32, range: RangeInclusive<i32>) -> Response {
    slide(ui, name, value, range, 1, |_| String::new(), false, false)
}
/// A slider with a dot above each position.
pub fn stops(ui: &mut Ui, name: &str, value: &mut i32, last: i32, show: impl Fn(i32) -> String) -> Response {
    slide(ui, name, value, 0..=last, 1, show, true, true)
}
fn slide(ui: &mut Ui, name: &str, value: &mut i32, range: RangeInclusive<i32>, step: i32, show: impl Fn(i32) -> String, dots: bool, labelled: bool) -> Response {
    let height = if labelled { 46.0 } else { 24.0 } + if dots { 12.0 } else { 0.0 };
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let bar = Rect::from_min_max(pos2(r.left() + 5.0, r.bottom() - 17.0), pos2(r.right() - 5.0, r.bottom() - 14.0));
    let hit = Rect::from_min_max(pos2(r.left(), bar.top() - 9.0), pos2(r.right(), r.bottom()));
    let mut response = ui.interact(hit, ui.scope_id().with(("slider", name)), Sense::click_and_drag());
    let (low, high) = (*range.start(), *range.end());
    let before = *value;
    if let Some(at) = response.interact_pointer_pos() {
        let share = ((at.x - bar.left()) / bar.width()).clamp(0.0, 1.0);
        let raw = low as f32 + share * (high - low) as f32;
        *value = low + ((raw - low as f32) / step as f32).round() as i32 * step;
        response.request_focus();
    }
    if response.has_focus() {
        let filter = egui::EventFilter { horizontal_arrows: true, ..Default::default() };
        ui.memory_mut(|m| m.set_focus_lock_filter(response.id, filter));
        ui.input(|i| {
            *value += step * i.num_presses(egui::Key::ArrowRight) as i32;
            *value -= step * i.num_presses(egui::Key::ArrowLeft) as i32;
        });
    }
    *value = (*value).clamp(low, high);
    if *value != before {
        response.mark_changed();
    }
    let share = (*value - low) as f32 / (high - low).max(1) as f32;
    let place = response.id.with("place");
    let share = if response.dragged() { put(ui.ctx(), place, share) } else { glide(ui.ctx(), place, share, 18.0, 0.002) };
    let hot = heat(ui, &response);
    let p = ui.painter();
    let enabled = ui.is_enabled();
    if labelled {
        text(p, r.left_top() + vec2(5.0, 10.0), Align2::LEFT_CENTER, name, font(13.0), if enabled { TEXT } else { MUTED });
        text(p, r.right_top() + vec2(-5.0, 10.0), Align2::RIGHT_CENTER, show(*value), font(13.0), mix(SOFT, TEXT, hot));
    }
    let x = egui::lerp(bar.left()..=bar.right(), share);
    if dots {
        for i in low..=high {
            let x = egui::lerp(bar.left()..=bar.right(), (i - low) as f32 / (high - low).max(1) as f32);
            let near = ease(ui.ctx(), response.id.with(("dot", i)), i == *value);
            p.circle_filled(pos2(x, bar.top() - 11.0), 2.0 + near, mix(MUTED, TEXT, near));
        }
    }
    p.rect_filled(bar, 0.0, TRACK);
    if enabled {
        let middle = bar.left() + (x - bar.left()) * 0.55;
        across(p, Rect::from_min_max(bar.min, pos2(middle, bar.bottom())), tone(130, 14, 22), accent());
        across(p, Rect::from_min_max(pos2(middle, bar.top()), pos2(x, bar.bottom())), accent(), TEXT);
    }
    let t = bar.center().y;
    let w = 4.0 + hot * 1.2;
    let handle = vec![pos2(x, t - 1.0 - hot), pos2(x + w, t + 3.0), pos2(x + w, t + 11.0 + hot), pos2(x - w, t + 11.0 + hot), pos2(x - w, t + 3.0)];
    if hot > 0.0 {
        p.circle_filled(pos2(x, t + 5.0), 13.0 * hot, accent().gamma_multiply(0.22 * hot));
    }
    p.add(Shape::convex_polygon(handle, if enabled { TEXT } else { MUTED }, Stroke::NONE));
    if response.has_focus() {
        p.rect_stroke(Rect::from_center_size(pos2(x, t + 5.0), vec2(14.0, 18.0)), 0.0, Stroke::new(1.0, TEXT), StrokeKind::Outside);
    }
    let now = *value;
    response.widget_info(|| WidgetInfo::slider(enabled, now as f64, name));
    response
}

/// Tabs with a glow under the open one.
pub fn tabs<T: Copy + PartialEq>(ui: &mut Ui, items: &[(T, &str)], open: &mut T, max: f32) {
    // Longer names get wider tabs when space is short.
    let texts: Vec<f32> = items.iter().map(|(_, n)| ui.painter().layout_no_wrap((*n).into(), bold(13.0), TEXT).size().x).collect();
    let spare = ui.available_width() - texts.iter().sum::<f32>();
    let pad = spare / items.len() as f32;
    let widths: Vec<f32> = texts.iter().map(|t| if ui.available_width() >= max * items.len() as f32 { max } else { t + pad }).collect();
    let (r, _) = ui.allocate_exact_size(vec2(widths.iter().sum(), 34.0), Sense::hover());
    let slots = [ui.painter().add(Shape::Noop), ui.painter().add(Shape::Noop)];
    let strip = ui.scope_id().with(("strip", items[0].1));
    ui.painter().line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, LINE));
    let mut x = r.left();
    for ((item, name), width) in items.iter().zip(widths) {
        let tab = Rect::from_min_size(pos2(x, r.top()), vec2(width, 34.0));
        x += width;
        let response = ui.interact(tab, ui.scope_id().with(("tab", name)), Sense::click());
        let selected = *open == *item;
        let hot = heat(ui, &response);
        let p = ui.painter();
        if selected {
            // The mark slides here from the tab that was open before.
            let left = r.left() + glide(ui.ctx(), strip.with("x"), tab.left() - r.left(), 18.0, 0.4);
            let mark = Rect::from_min_size(pos2(left, r.top()), vec2(glide(ui.ctx(), strip.with("w"), width, 18.0, 0.4), 34.0));
            let clear = deep().gamma_multiply(0.0);
            p.set(slots[0], shade(mark, [clear, clear, deep(), deep()]));
            p.set(slots[1], Shape::line_segment([mark.left_bottom(), mark.right_bottom()], Stroke::new(2.5, accent())));
        } else if hot > 0.0 {
            down(p, tab, Color32::TRANSPARENT, tone(58, 34, 36).gamma_multiply(hot));
        }
        let color = if selected { TEXT } else { mix(SOFT, TEXT, hot) };
        short(p, tab.center(), Align2::CENTER_CENTER, name, if selected { bold(13.0) } else { font(13.0) }, color, width - 4.0);
        if finish(ui, response, Role::Tab, selected, name, tab.shrink(3.0)).clicked() {
            *open = *item;
        }
    }
    ui.add_space(12.0);
    let now = items.iter().position(|(item, _)| *item == *open);
    reveal(ui, strip.with("page"), now);
}

pub struct Tile<'a> {
    pub icon: Icon,
    pub name: &'a str,
    pub about: &'a str,
    pub on: bool,
}

/// A grid of large tiles. `choice` tiles are outlined when chosen; others glow when on.
pub fn tiles(ui: &mut Ui, items: &[Tile], choice: bool, per_row: usize) -> Option<usize> {
    tiles_up_to(ui, items, choice, per_row, 214.0)
}
/// Tiles that always fill the row.
pub fn wide_tiles(ui: &mut Ui, items: &[Tile], choice: bool, per_row: usize) -> Option<usize> {
    tiles_up_to(ui, items, choice, per_row, f32::INFINITY)
}
fn tiles_up_to(ui: &mut Ui, items: &[Tile], choice: bool, per_row: usize, widest: f32) -> Option<usize> {
    let gap = 10.0;
    let width = ((ui.available_width() - gap * (per_row - 1) as f32) / per_row as f32).min(widest);
    let height = 175.0;
    let rows = items.len().div_ceil(per_row);
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), rows as f32 * (height + gap) - gap), Sense::hover());
    let mut clicked = None;
    for (i, t) in items.iter().enumerate() {
        let at = area.min + vec2((i % per_row) as f32 * (width + gap), (i / per_row) as f32 * (height + gap));
        let r = Rect::from_min_size(at, vec2(width, height));
        if !ui.is_rect_visible(r) {
            continue;
        }
        let response = ui.interact(r, ui.scope_id().with(("tile", t.name)), Sense::click());
        let enabled = ui.is_enabled();
        let on = ease(ui.ctx(), response.id.with("on"), t.on);
        let (hot, push) = (heat(ui, &response), press(ui, &response));
        let p = ui.painter();
        let fill = mix(CARD, Color32::from_rgb(42, 42, 42), hot);
        let rim = LINE.gamma_multiply(hot);
        if choice {
            plate(p, r, mix(fill, tone(40, 20, 23), on), Stroke::new(1.0, mix(rim, accent(), on)));
        } else {
            plate(p, r, fill, Stroke::new(1.0, rim));
            // The light rises when the tile is switched on.
            let glow = tone(120, 22, 31);
            let height = r.height() * 0.5 * on;
            down(p, Rect::from_min_max(pos2(r.left(), r.bottom() - height), r.max), glow.gamma_multiply(0.0), glow.gamma_multiply(0.55 * on));
        }
        p.line_segment([r.left_bottom(), r.right_bottom()], Stroke::new(1.0, LINE));
        if on > 0.0 {
            // The line grows from the middle.
            let half = vec2(r.width() / 2.0 * on, 0.0);
            p.line_segment([r.center_bottom() - half, r.center_bottom() + half], Stroke::new(2.5, accent()));
        }
        let ink = if !enabled { LINE } else if choice { mix(TEXT, accent(), on) } else { TEXT };
        icons::draw_scaled(p, r.center_top() + vec2(0.0, 48.0), 46.0, 1.0 + hot * 0.09 - push * 0.12, t.icon, ink);
        text(p, r.center_top() + vec2(0.0, 92.0), Align2::CENTER_CENTER, t.name, font(13.5), if enabled { TEXT } else { MUTED });
        centered(p, r.center_top() + vec2(0.0, 107.0), t.about, font(11.5), MUTED, width - 28.0, 3);
        let role = if choice { Role::RadioButton } else { Role::Switch };
        if finish(ui, response, role, t.on, t.name, r).clicked() {
            clicked = Some(i);
        }
    }
    clicked
}

/// A framed area that holds other widgets.
pub fn framed<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::new()
        .fill(WELL)
        .stroke(Stroke::new(1.0, LINE))
        .inner_margin(egui::Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

pub fn check(ui: &mut Ui, name: &str, on: bool, color: Color32) -> bool {
    let (r, response) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
    let b = Rect::from_center_size(r.left_center() + vec2(8.0, 0.0), vec2(14.0, 14.0));
    let (t, hot) = (ease(ui.ctx(), response.id.with("on"), on), heat(ui, &response));
    let p = ui.painter();
    p.rect(b, 0.0, mix(WELL, color, t), Stroke::new(1.0, mix(SOFT, TEXT, hot)), StrokeKind::Inside);
    if t > 0.0 {
        icons::draw_scaled(p, b.center(), 12.0, t, Icon::Check, WELL);
    }
    short(p, r.left_center() + vec2(24.0, 0.0), Align2::LEFT_CENTER, name, font(12.5), TEXT, r.width() - 26.0);
    finish(ui, response, Role::CheckBox, on, name, b).clicked()
}

/// A fan that turns with its real speed.
pub fn fan(ui: &Ui, center: Pos2, size: f32, name: &str, rpm: Option<u32>) {
    let rpm = rpm.unwrap_or(0);
    let angle = motion::spin(ui.ctx(), egui::Id::unique(("fan", name)), rpm);
    icons::draw_turned(ui.painter(), center, size, angle, Icon::Fan, if rpm > 0 { TEXT } else { LINE });
}

/// The color of the keyboard at `x`, from 0 at the left to 1 at the right. The four zones blend where they meet.
pub fn zone_color(zones: &[[u8; 3]; 4], x: f32) -> Color32 {
    let at = (x * 4.0 - 0.5).clamp(0.0, 3.0);
    let i = (at as usize).min(2);
    let t = ((at - i as f32 - 0.5) * 3.0 + 0.5).clamp(0.0, 1.0);
    let [a, b] = [zones[i], zones[i + 1]].map(|[r, g, b]| Color32::from_rgb(r, g, b));
    mix(a, b, t)
}

/// Key widths of each row, 15 units in all.
const KEYS: [&[f32]; 6] = [
    &[1.0; 15],
    &[1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 2.0],
    &[1.5, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.5],
    &[1.75, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 2.25],
    &[2.25, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 2.75],
    &[1.25, 1.0, 1.25, 1.25, 5.25, 1.0, 1.0, 1.0, 1.0, 1.0],
];

/// A lit keyboard with the light bar under it. `level` is the brightness from 0 to 1.
pub fn keyboard(p: &Painter, r: Rect, zones: &[[u8; 3]; 4], level: f32) {
    let board = Rect::from_min_max(r.min, r.max - vec2(0.0, 20.0));
    p.rect(board, 5.0, Color32::from_rgb(12, 12, 13), Stroke::new(1.0, LINE), StrokeKind::Inside);
    let inner = board.shrink(7.0);
    let light = |x: f32| zone_color(zones, (x - r.left()) / r.width()).gamma_multiply(level);
    let unit = inner.width() / 15.0;
    // The top row is lower than the others.
    let height = inner.height() / 5.65;
    let mut y = inner.top();
    for (n, row) in KEYS.iter().enumerate() {
        let tall = if n == 0 { height * 0.65 } else { height };
        let mut x = inner.left();
        for wide in *row {
            let key = Rect::from_min_size(pos2(x, y), vec2(wide * unit, tall)).shrink(1.6);
            let ink = light(key.center().x);
            p.rect_filled(key.expand(1.4), 3.5, ink.gamma_multiply(0.3));
            p.rect(key, 2.5, Color32::from_rgb(24, 24, 26), Stroke::new(1.0, mix(Color32::from_rgb(46, 46, 48), ink, 0.75 * level)), StrokeKind::Inside);
            let mark = Rect::from_center_size(key.center(), vec2((wide * unit * 0.3).min(40.0), (tall * 0.16).max(1.5)));
            p.rect_filled(mark, 1.0, mix(Color32::from_rgb(70, 70, 72), ink, level));
            x += wide * unit;
        }
        y += tall;
    }
    let bar = Rect::from_min_max(pos2(r.left() + 6.0, board.bottom() + 4.0), pos2(r.right() - 6.0, board.bottom() + 7.0));
    p.rect_filled(bar, 1.5, TRACK);
    let steps = 24;
    for i in 0..steps {
        let at = |i: i32| egui::lerp(bar.left()..=bar.right(), i as f32 / steps as f32);
        let part = Rect::from_min_max(pos2(at(i), bar.top()), pos2(at(i + 1), bar.bottom()));
        let (a, b) = (light(part.left()), light(part.right()));
        across(p, part, a, b);
        let (soft, none) = ((a.gamma_multiply(0.45), b.gamma_multiply(0.45)), Color32::TRANSPARENT);
        gradient(p, Rect::from_min_max(part.left_bottom(), pos2(part.right(), r.bottom())), [soft.0, soft.1, none, none]);
    }
}

/// A dark panel with marked corners.
pub fn panel(p: &Painter, r: Rect) {
    p.rect(r, 0.0, WELL, Stroke::new(1.0, LINE), StrokeKind::Inside);
    brackets(p, r, 7.0, Stroke::new(1.5, SOFT));
}

/// A picture, a title and a line of text in the middle of an empty page.
pub fn empty_page(ui: &mut Ui, icon: Icon, title: &str, about: &str) {
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 190.0), Sense::hover());
    let p = ui.painter();
    panel(p, r);
    p.circle_filled(r.center_top() + vec2(0.0, 66.0), 46.0, tone(30, 22, 23));
    icons::draw(p, r.center_top() + vec2(0.0, 66.0), 52.0, icon, SOFT);
    text(p, r.center_top() + vec2(0.0, 134.0), Align2::CENTER_CENTER, title, bold(15.0), TEXT);
    centered(p, r.center_top() + vec2(0.0, 147.0), about, font(12.5), MUTED, r.width() - 60.0, 2);
}

/// A key as it looks on a keyboard.
pub fn key_cap(p: &Painter, r: Rect, name: &str, down: bool) {
    let r = r.translate(vec2(0.0, if down { 1.0 } else { 0.0 }));
    p.rect_filled(r.translate(vec2(0.0, 2.0)), 3.0, Color32::from_rgb(10, 10, 10));
    p.rect(r, 3.0, if down { deep() } else { Color32::from_rgb(40, 40, 42) }, Stroke::new(1.0, if down { accent() } else { LINE }), StrokeKind::Inside);
    short(p, r.center(), Align2::CENTER_CENTER, name, font(12.0), TEXT, r.width() - 8.0);
}

/// A round scale from 0 to 1, with a ring of marks around it that shows `level`.
pub fn dial(p: &Painter, center: Pos2, radius: f32, share: f32, level: f32, lit: bool) {
    let at = |t: f32, radius: f32| {
        let a = (0.75 + 1.5 * t) * std::f32::consts::PI;
        center + radius * vec2(a.cos(), a.sin())
    };
    let ring = |from: f32, to: f32, color: &dyn Fn(f32) -> Color32| {
        let steps = ((to - from) * 72.0).ceil().max(1.0) as i32;
        let mut mesh = Mesh::default();
        for i in 0..=steps {
            let t = egui::lerp(from..=to, i as f32 / steps as f32);
            mesh.colored_vertex(at(t, radius - 4.0), color(t));
            mesh.colored_vertex(at(t, radius + 4.0), color(t));
            if i > 0 {
                let n = i as u32 * 2;
                mesh.add_triangle(n - 2, n - 1, n);
                mesh.add_triangle(n - 1, n, n + 1);
            }
        }
        p.add(Shape::mesh(mesh));
    };
    ring(0.0, 1.0, &|_| TRACK);
    if share > 0.0 {
        let dark = tone(130, 14, 22);
        ring(0.0, share, &|t| if !lit { MUTED } else { mix(mix(dark, accent(), (t / share * 1.6).min(1.0)), TEXT, ((t / share - 0.7) / 0.3).max(0.0) * 0.8) });
        p.circle_filled(at(share, radius), 7.0, if lit { TEXT } else { MUTED });
    }
    for i in 0..=40 {
        let t = i as f32 / 40.0;
        let on = level > 0.004 && t <= level;
        let color = if on { mix(cool(), accent(), t) } else { Color32::from_rgb(44, 44, 44) };
        p.line_segment([at(t, radius + 13.0), at(t, radius + 20.0)], Stroke::new(2.0, color));
    }
}

/// A battery with its charge, and a mark where charging stops. `sweep` from 0 to 1 moves a light over it.
pub fn battery(p: &Painter, r: Rect, share: f32, limit: Option<f32>, sweep: Option<f32>) {
    let body = Rect::from_min_max(r.min, r.max - vec2(12.0, 0.0));
    p.rect_filled(Rect::from_center_size(pos2(body.right() + 7.0, r.center().y), vec2(8.0, r.height() * 0.4)), 0.0, SOFT);
    p.add(Shape::convex_polygon(cut(body, 14.0), Color32::from_rgb(22, 22, 22), Stroke::new(2.0, SOFT)));
    let inner = body.shrink(9.0);
    let count = 20;
    let step = inner.width() / count as f32;
    for i in 0..count {
        let t = (i as f32 + 0.5) / count as f32;
        let cell = Rect::from_min_size(pos2(inner.left() + i as f32 * step, inner.top()), vec2(step - 3.0, inner.height()));
        let full = share >= i as f32 / count as f32 + 0.01;
        let mut color = if !full { Color32::from_rgb(38, 38, 38) } else if share <= 0.2 { WARN } else { mix(cool(), accent(), t) };
        if let Some(at) = sweep {
            let near = (1.0 - (at * 1.3 - 0.15 - t).abs() * 6.0).max(0.0);
            color = mix(color, TEXT, near * if full { 0.55 } else { 0.18 });
        }
        // The last cell leaves room for the cut corner.
        let cell = if i == count - 1 { cell.with_min_y(cell.top() + 5.0) } else { cell };
        p.rect_filled(cell, 0.0, color);
    }
    if let Some(limit) = limit.filter(|l| *l < 1.0) {
        let x = inner.left() + inner.width() * limit - 1.5;
        p.line_segment([pos2(x, body.top() - 6.0), pos2(x, body.bottom() + 6.0)], Stroke::new(2.0, TEXT));
        text(p, pos2(x, body.top() - 8.0), Align2::CENTER_BOTTOM, format!("Stops at {:.0}%", limit * 100.0), font(11.5), SOFT);
    }
}

/// The frame of `cut_picture`, filled with a color that changes from top to bottom.
pub fn cut_fill(p: &Painter, r: Rect, top: Color32, bottom: Color32) {
    let mut mesh = Mesh::default();
    for at in cut(r, 18.0) {
        mesh.colored_vertex(at, mix(top, bottom, (at.y - r.top()) / r.height()));
    }
    for i in 1..4 {
        mesh.add_triangle(0, i, i + 1);
    }
    p.add(Shape::mesh(mesh));
}

/// A picture in a frame with its upper right corner cut off. `zoom` above 1 shows less of it, larger.
pub fn cut_picture(p: &Painter, r: Rect, texture: &egui::TextureHandle, zoom: f32, tint: Color32) {
    let size = texture.resolution_vec2();
    // Fills the frame without changing the picture's shape.
    let fit = (r.width() / size.x).max(r.height() / size.y) * zoom;
    let part = vec2(r.width() / (size.x * fit), r.height() / (size.y * fit));
    let mut mesh = Mesh::with_texture(texture.id());
    for at in cut(r, 18.0) {
        let from_center = (at - r.center()) / r.size();
        mesh.vertices.push(egui::epaint::Vertex { pos: at, uv: pos2(0.5, 0.5) + from_center * part, color: tint });
    }
    for i in 1..4 {
        mesh.add_triangle(0, i, i + 1);
    }
    p.add(Shape::mesh(mesh));
}
