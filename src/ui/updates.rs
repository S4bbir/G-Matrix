//! The Update Center: what ASUS offers for this laptop, and what is installed.
use super::{App, Question, icons::Icon, theme::*, widgets::*};
use eframe::egui::{self, Align2, Color32, Id, Modal, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};
use gmatrix::{Result, install::{self, Outcome, Stage}, system, updates::{self, Item, Status, Updates}};
use std::sync::{Arc, Mutex, MutexGuard, atomic::{AtomicBool, Ordering::Relaxed}};

type Found = Arc<Mutex<Option<(Result<Updates>, Option<String>)>>>;

/// The update being installed, or the last one.
pub struct Job {
    pub item: Item,
    pub stage: Option<Stage>,
    pub result: Option<Result<Outcome>>,
    stop: Arc<AtomicBool>,
}

#[derive(Clone, Default)]
pub struct Center {
    /// Set once the page was opened. Until then nothing is sent.
    pub asked: bool,
    /// Filled by the thread that asks ASUS.
    pub found: Found,
    all: bool,
    /// The update the user is asked about.
    pub asking: Option<Item>,
    pub job: Arc<Mutex<Option<Job>>>,
}
fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(|e| e.into_inner())
}
impl Center {
    fn is_busy(&self) -> bool {
        lock(&self.job).as_ref().is_some_and(|j| j.result.is_none())
    }
    fn install(&self, item: Item, ctx: &egui::Context) {
        let stop = Arc::new(AtomicBool::new(false));
        *lock(&self.job) = Some(Job { item: item.clone(), stage: None, result: None, stop: stop.clone() });
        if cfg!(test) {
            return;
        }
        let (job, found, ctx) = (self.job.clone(), self.found.clone(), ctx.clone());
        std::thread::spawn(move || {
            let tell = |stage| {
                if let Some(job) = &mut *lock(&job) {
                    job.stage = Some(stage);
                }
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            };
            let result = install::install(&item, &stop, &tell);
            if matches!(result, Ok(Outcome::Finished)) {
                // Shows what is really installed now.
                let answer = updates::check();
                if let (Ok(new), Some((old, _))) = (answer, &mut *lock(&found)) {
                    *old = Ok(new);
                }
            }
            if let Some(job) = &mut *lock(&job) {
                job.result = Some(result);
            }
            ctx.request_repaint();
        });
    }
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

const SUPPORT: &str = "https://www.asus.com/support/download-center/";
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

/// Returns the update that was clicked.
fn table(ui: &mut Ui, items: &[&Item]) -> Option<Item> {
    let mut clicked = None;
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
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(about).clicked() {
            clicked = Some((*item).clone());
        }
    }
    clicked
}

fn megabytes(bytes: u64) -> String {
    if bytes >= 1 << 30 { format!("{:.2} GB", bytes as f64 / (1u64 << 30) as f64) } else { format!("{:.1} MB", bytes as f64 / (1 << 20) as f64) }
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
        self.update_progress(ui);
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
            again = inside.add_enabled_ui(!waiting && !self.center.is_busy(), |ui| icon_button(ui, Icon::Sync, "Refresh", false)).inner.clicked();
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
                    } else if let Some(item) = ui.push_id(name, |ui| table(ui, &shown)).inner {
                        self.center.asking = Some(item);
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
        muted(ui, "Only the model name is sent to ASUS. The serial number stays on this screen. Click a version to install it. GMatrix checks that the file really comes from ASUS before it starts.");
        ui.add_space(8.0);
        if row(ui, "ASUS support", "Manuals and older versions on ASUS's site.", 140.0, |ui| button(ui, "Open site").clicked()) {
            open(SUPPORT);
        }
        if again {
            self.center.ask(ui.ctx());
        }
        self.ask_to_update(ui.ctx());
    }

    /// Says how far the update is.
    fn update_progress(&mut self, ui: &mut Ui) {
        let (mut close, mut restart, mut site) = (false, false, false);
        {
            let job = lock(&self.center.job);
            let Some(job) = &*job else { return };
            let name = format!("{} {}", job.item.title, job.item.version);
            let stopping = job.stop.load(Relaxed);
            let (heading, about, color) = match (&job.result, job.stage) {
                (None, _) if stopping => (format!("Stopping {name}"), String::new(), SOFT),
                (None, None) => (format!("Starting the download of {name}"), String::new(), TEXT),
                (None, Some(Stage::Downloading(done, all))) => {
                    (format!("Downloading {name}"), all.map_or(megabytes(done), |all| format!("{} of {}", megabytes(done), megabytes(all))), TEXT)
                }
                (None, Some(Stage::Checking)) => (format!("Checking {name}"), "Makes sure that the file really comes from ASUS.".into(), TEXT),
                (None, Some(Stage::Running)) => ("ASUS's installer is open".into(), format!("Follow its window to install {name}."), TEXT),
                (Some(Ok(Outcome::Finished)), _) => {
                    let restart = if job.item.restart { " Restart Windows to finish the update." } else { "" };
                    (format!("The installer for {name} is done"), format!("The list below shows what is installed now.{restart}"), GOOD)
                }
                (Some(Ok(Outcome::Cancelled)), _) => (format!("{name} was not installed"), "The update was cancelled.".into(), SOFT),
                (Some(Err(e)), _) => (format!("{name} was not installed"), e.clone(), WARN),
            };
            framed(ui, |ui| {
                ui.label(RichText::new(heading).font(bold(15.0)).color(color));
                if !about.is_empty() {
                    muted(ui, &about);
                }
                if let (None, Some(Stage::Downloading(done, Some(all)))) = (&job.result, job.stage) {
                    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 8.0), Sense::hover());
                    ui.painter().rect_filled(r, 0.0, LINE);
                    let share = done as f32 / all.max(1) as f32;
                    ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width() * share, r.height())), 0.0, accent());
                }
                ui.horizontal(|ui| match (&job.result, job.stage) {
                    // ASUS's own window has its own way to cancel.
                    (None, Some(Stage::Running)) => {}
                    (None, _) => {
                        if ui.add_enabled_ui(!stopping, |ui| button(ui, "Stop").clicked()).inner {
                            job.stop.store(true, Relaxed);
                        }
                    }
                    (Some(result), _) => {
                        if job.item.restart && matches!(result, Ok(Outcome::Finished)) {
                            restart = main_button(ui, "Restart now").clicked();
                        }
                        if result.is_err() {
                            site = button(ui, "Open ASUS's site").clicked();
                        }
                        close = button(ui, "Close").clicked();
                    }
                });
            });
            ui.add_space(12.0);
        }
        if restart {
            self.question = Some(Question::Restart);
        }
        if site {
            open(SUPPORT);
        }
        if close {
            *lock(&self.center.job) = None;
        }
    }

    /// Nothing is downloaded before the user says yes.
    fn ask_to_update(&mut self, ctx: &egui::Context) {
        let Some(item) = self.center.asking.clone() else { return };
        let battery = &self.snap.battery;
        let store = item.store_page().filter(|_| item.in_store());
        let mut lines = vec![];
        let mut ready = false;
        let heading = if store.is_some() {
            lines.push("This app comes from the Microsoft Store, which installs and updates it.".to_owned());
            format!("Open {} in the Microsoft Store?", item.title)
        } else if item.status == Status::NotHere {
            lines.push("It is made for a part that this laptop does not have.".to_owned());
            format!("{} is not for this laptop", item.title)
        } else if !install::can_install(&item) {
            lines.push("ASUS offers it only as a file that Windows cannot install. ASUS's site explains how it works.".to_owned());
            format!("{} cannot be installed from here", item.title)
        } else if item.is_older() {
            lines.push(format!("You have version {}. ASUS offers the older {}.", item.installed.as_deref().unwrap_or_default(), item.version));
            format!("Your {} is newer", item.title)
        } else if item.firmware && item.status == Status::Updated {
            lines.push(format!("You have version {}.", item.installed.as_deref().unwrap_or(&item.version)));
            format!("{} is up to date", item.title)
        } else if self.center.is_busy() {
            lines.push("Another update is still being installed. Wait until it is done.".to_owned());
            "One update at a time".into()
        } else if self.snap.read_only {
            lines.push("GMatrix runs in read-only mode and installs nothing.".to_owned());
            "Read-only mode".into()
        } else {
            ready = true;
            lines.push(match &item.installed {
                Some(old) => format!("You have version {old}. ASUS offers {} ({}).", item.version, item.size),
                None => format!("ASUS offers version {} ({}). GMatrix can't tell which one you have.", item.version, item.size),
            });
            lines.push("GMatrix downloads it from ASUS, checks it and starts ASUS's installer. Windows asks for your approval.".to_owned());
            if item.firmware {
                lines.push("Save your work and close other programs first. The laptop may restart by itself. Do not turn it off or close the lid until the update is done, or it may not start again.".to_owned());
                lines.push("If your drive is encrypted, have your BitLocker recovery key ready. Windows may ask for it after the update.".to_owned());
                if !battery.plugged_in || battery.percent.is_some_and(|p| p < 30) {
                    ready = false;
                    lines.push("Connect the charger and charge to at least 30% to continue.".to_owned());
                }
            }
            if item.status == Status::Updated { format!("Install {} again?", item.title) } else { format!("Update {} now?", item.title) }
        };
        let (mut yes, mut no) = (false, false);
        let modal = Modal::new(Id::unique("update question")).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.add_space(4.0);
            ui.label(RichText::new(heading).font(bold(17.0)));
            ui.add_space(4.0);
            for line in &lines {
                ui.label(RichText::new(line).color(MUTED));
                ui.add_space(6.0);
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if store.is_some() {
                    yes = main_button(ui, "Open the Store").clicked();
                } else if ready {
                    yes = main_button(ui, if item.status == Status::Updated { "Install again" } else { "Update now" }).clicked();
                }
                no = button(ui, if yes || ready || store.is_some() { "Cancel" } else { "OK" }).clicked();
            });
        });
        if yes {
            match &store {
                Some(page) => open(page),
                None => self.center.install(item, ctx),
            }
        }
        if yes || no || modal.should_close() {
            self.center.asking = None;
        }
    }
}
