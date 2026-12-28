//! The Update Center: what ASUS offers for this laptop, and what is installed.
use super::{App, icons::Icon, theme::*, widgets::*};
use eframe::egui::{self, Align2, Color32, Rect, Sense, Stroke, Ui, pos2, vec2};
use gmatrix::{Result, system, updates::{self, Item, Status, Updates}};
use std::sync::{Arc, Mutex};

type Found = Arc<Mutex<Option<(Result<Updates>, Option<String>)>>>;

#[derive(Default)]
pub struct Center {
    /// Set once the page was opened. Until then nothing is sent.
    pub asked: bool,
    /// Filled by the thread that asks ASUS.
    pub found: Found,
    all: bool,
}
impl Center {
    fn ask(&mut self, ctx: &egui::Context) {
        self.asked = true;
        self.found = Found::default();
        if cfg!(test) {
            return;
        }
        let (found, ctx) = (self.found.clone(), ctx.clone());
        std::thread::spawn(move || {
            let answer = (updates::check(), updates::serial_number());
            *found.lock().unwrap_or_else(|e| e.into_inner()) = Some(answer);
            ctx.request_repaint();
        });
    }
}

const GOOD: Color32 = Color32::from_rgb(84, 214, 120);

fn look(status: Status) -> (Color32, &'static str) {
    match status {
        Status::New => (accent(), "Update available"),
        Status::Updated => (GOOD, "Updated"),
        Status::Unknown => (MUTED, "Can't check the installed version"),
        Status::NotHere => (LINE, "Not for this laptop's parts"),
    }
}

/// Where the columns start, as a share of the width.
const COLUMNS: [f32; 5] = [0.0, 0.19, 0.51, 0.63, 0.8];

fn table(ui: &mut Ui, items: &[&Item]) {
    let line = |ui: &mut Ui, height: f32| {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
        r
    };
    let cell = |ui: &Ui, r: Rect, i: usize, s: &str, f: egui::FontId, color: Color32| {
        let inner = r.shrink2(vec2(16.0, 0.0));
        let start = inner.left() + inner.width() * COLUMNS[i];
        let end = inner.left() + inner.width() * COLUMNS.get(i + 1).copied().unwrap_or(1.0);
        short(ui.painter(), pos2(start, r.center().y), Align2::LEFT_CENTER, s, f, color, end - start - 10.0)
    };
    ui.spacing_mut().item_spacing.y = 2.0;
    let head = line(ui, 24.0);
    for (i, name) in ["Category", "Name", "Date", "Installed", "ASUS offers"].into_iter().enumerate() {
        cell(ui, head, i, name, font(11.5), MUTED);
    }
    for (n, item) in items.iter().enumerate() {
        let r = line(ui, 32.0);
        let (color, about) = look(item.status);
        ui.painter().rect_filled(r, 0.0, if n % 2 == 0 { CARD } else { CARD.gamma_multiply(0.55) });
        if item.status == Status::New {
            ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(3.0, r.height())), 0.0, accent());
        }
        cell(ui, r, 0, &item.category, font(12.5), SOFT);
        cell(ui, r, 1, &item.title, bold(12.5), TEXT);
        cell(ui, r, 2, &item.date, font(12.0), SOFT);
        cell(ui, r, 3, item.installed.as_deref().unwrap_or("\u{2013}"), font(12.5), SOFT);
        let store = item.in_store();
        let offered = if store { "Microsoft Store" } else { &item.version };
        let inner = r.shrink2(vec2(16.0, 0.0));
        let link = Rect::from_min_max(pos2(inner.left() + inner.width() * COLUMNS[4] - 16.0, r.top()), r.max);
        let response = ui.interact(link, ui.scope_id().with(("update", n)), Sense::click());
        let ink = mix(color, TEXT, if response.hovered() { 0.45 } else { 0.0 });
        ui.painter().circle_filled(link.left_center() + vec2(5.0, 0.0), 3.5, color);
        let f = if item.status == Status::New { bold(12.5) } else { font(12.5) };
        let start = link.left() + 16.0;
        let width = ui.painter().layout_no_wrap(offered.to_owned(), f.clone(), ink).size().x.min(link.right() - start - 10.0);
        cell(ui, r, 4, offered, f, ink);
        ui.painter().hline(start..=start + width, r.center().y + 8.5, Stroke::new(1.0, ink.gamma_multiply(0.5)));
        let name = format!("{} {offered}", item.title);
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Link, true, &name));
        let place = if store { "Opens the Microsoft Store page" } else { "Opens ASUS's download" };
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(format!("{about}\n{place} in your browser")).clicked() {
            open(&item.link);
        }
    }
}

/// Tests press every link and must not open a browser.
pub(super) fn open(link: &str) {
    if !cfg!(test) {
        system::open_link(link);
    }
}

impl App {
    pub(super) fn update_center(&mut self, ui: &mut Ui) {
        if !self.center.asked {
            self.center.ask(ui.ctx());
        }
        let found = self.center.found.clone();
        let found = found.lock().unwrap_or_else(|e| e.into_inner());
        let waiting = found.is_none();
        let (headline, color) = match &*found {
            None => ("Asking ASUS\u{2026}".into(), SOFT),
            Some((Err(_), _)) => ("The check did not work".into(), WARN),
            Some((Ok(u), _)) if u.count() == 0 => ("No new updates".into(), GOOD),
            Some((Ok(u), _)) => (format!("New updates: {}", u.count()), accent()),
        };
        let mut again = false;
        framed(ui, |ui| {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
            text(ui.painter(), r.left_top() + vec2(0.0, 11.0), Align2::LEFT_CENTER, &headline, bold(16.0), color);
            let laptop = format!("{}   BIOS {}", self.snap.model, self.snap.bios);
            text(ui.painter(), r.left_top() + vec2(0.0, 31.0), Align2::LEFT_CENTER, &laptop, font(12.0), SOFT);
            if let Some((_, Some(serial))) = &*found {
                let shown = text(ui.painter(), r.right_center() - vec2(130.0, 0.0), Align2::RIGHT_CENTER, serial, bold(13.0), TEXT);
                text(ui.painter(), shown.left_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER, "Serial", font(12.0), MUTED);
            }
            let side = Rect::from_min_max(pos2(r.right() - 116.0, r.top() + 4.0), r.right_bottom());
            let mut inside = ui.new_child(egui::UiBuilder::new().max_rect(side));
            again = inside.add_enabled_ui(!waiting, |ui| icon_button(ui, Icon::Sync, "Refresh", false)).inner.clicked();
        });
        ui.add_space(12.0);
        let mut hidden = 0;
        match &*found {
            Some((Ok(all), _)) => {
                for (name, items) in [("BIOS", &all.bios), ("Drivers and Software", &all.drivers)] {
                    let shown: Vec<&Item> = items.iter().filter(|i| self.center.all || i.status != Status::NotHere).collect();
                    hidden += items.iter().filter(|i| i.status == Status::NotHere).count();
                    section(ui, name);
                    if shown.is_empty() {
                        muted(ui, "ASUS lists nothing here for this model.");
                    } else {
                        ui.push_id(name, |ui| table(ui, &shown));
                    }
                    ui.add_space(12.0);
                }
                ui.horizontal(|ui| {
                    for status in [Status::Unknown, Status::Updated, Status::New] {
                        let (color, about) = look(status);
                        let (dot, _) = ui.allocate_exact_size(vec2(10.0, 18.0), Sense::hover());
                        ui.painter().circle_filled(dot.center(), 4.0, color);
                        muted(ui, about);
                        ui.add_space(14.0);
                    }
                });
                if hidden > 0 {
                    let about = format!("{hidden} from ASUS's list for this model, such as for another touchpad or network chip.");
                    if toggle_row(ui, "Show drivers for parts this laptop does not have", &about, self.center.all) {
                        self.center.all = !self.center.all;
                    }
                }
            }
            Some((Err(e), _)) => {
                ui.label(e);
            }
            None => {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
            }
        }
        drop(found);
        muted(ui, "Only the model name is sent to ASUS. The serial number stays on this screen. GMatrix installs no updates itself: a version opens in your browser.");
        ui.add_space(8.0);
        if row(ui, "ASUS support", "Manuals and older versions on ASUS's site.", 140.0, |ui| button(ui, "Open site").clicked()) {
            open("https://www.asus.com/support/download-center/");
        }
        if again {
            self.center.ask(ui.ctx());
        }
    }
}
