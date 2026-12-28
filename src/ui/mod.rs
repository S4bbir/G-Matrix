//! The GMatrix window.
mod device;
mod gear;
mod home;
mod icons;
mod manual;
mod monitor;
mod updates;
mod motion;
mod new_version;
pub mod overlay;
mod pages;
#[cfg(test)]
mod tests;
mod theme;
mod widgets;

use eframe::egui::{self, Align2, CentralPanel, Color32, Frame, Id, Modal, Panel, Rect, RichText, Sense, Stroke, UiBuilder, ViewportCommand, pos2, vec2};
use gmatrix::{
    gpu::GpuMode,
    processes,
    service::{Command, Handle, Snapshot},
    tuning::Profile,
};
use icons::Icon;
use std::time::Instant;
use theme::*;
use tray_icon::{
    MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Home,
    System,
    Manual,
    /// When the lights may be on.
    Lights,
    Devices,
    /// The settings of a mouse, keyboard or headset.
    Gear,
    Aura,
    Scenario,
    Macros,
    Library,
    Display,
    /// The real-time monitor on top of games.
    Overlay,
    Features,
    Settings,
}
impl Page {
    pub const ALL: [(Page, &'static str); 14] = [
        (Page::Home, "Home"),
        (Page::System, "System Settings"),
        (Page::Manual, "Edit Manual Mode"),
        (Page::Lights, "General Settings"),
        (Page::Devices, "Devices"),
        (Page::Gear, "Device Settings"),
        (Page::Aura, "Aura Sync"),
        (Page::Scenario, "Scenario Profiles"),
        (Page::Macros, "Macros"),
        (Page::Library, "Game Library"),
        (Page::Display, "Display Settings"),
        (Page::Overlay, "Overlay"),
        (Page::Features, "Feature Library"),
        (Page::Settings, "Settings"),
    ];
    /// The entry of the side menu this page belongs to.
    fn rail(self) -> Page {
        if self == Page::Aura { Page::Aura } else { Page::Home }
    }
    fn title(self) -> &'static str {
        Self::ALL.iter().find(|(p, _)| *p == self).map_or("", |(_, n)| n)
    }
}

pub const HOME: (Page, device::Tab) = (Page::Home, device::Tab::Configuration);

/// Finds `--page=name` or `--page=system:tab`.
pub fn start_page(argument: &str) -> Option<(Page, device::Tab)> {
    let (page, tab) = argument.split_once(':').unwrap_or((argument, ""));
    let page = Page::ALL.iter().find(|(p, _)| format!("{p:?}").eq_ignore_ascii_case(page))?.0;
    let tab = device::Tab::ALL.iter().find(|(t, _)| format!("{t:?}").eq_ignore_ascii_case(tab));
    Some((page, tab.map_or(device::Tab::Configuration, |t| t.0)))
}

#[derive(Clone)]
enum Question {
    Gpu(GpuMode),
    /// A choice and its name.
    GraphicsMemory(usize, String),
    Restart,
    StopApp(processes::App),
    StopGpuApps,
    StopServices,
    RemoveManual(u32),
    RemoveMacro(usize),
}

pub struct App {
    service: Handle,
    snap: Snapshot,
    page: Page,
    tab: device::Tab,
    display_tab: u8,
    aura_tab: u8,
    /// The page that opened the light settings.
    lights_from: Page,
    narrow: bool,
    sound: device::Sound,
    photo: Option<home::Photo>,
    covers: pages::Covers,
    recording_since: Option<Instant>,
    /// The macro being tried, and when that was asked for.
    trying: Option<(usize, Instant)>,
    settings_tab: u8,
    manual: manual::Editor,
    monitor: monitor::Monitor,
    center: updates::Center,
    newer: new_version::NewVersion,
    gear: gear::Shown,
    on_top: bool,
    /// Lighting being edited, and when it was sent.
    light: Option<(gmatrix::aura::Lighting, Option<Instant>)>,
    /// The theme color being chosen, and when it was sent.
    accent: Option<([u8; 3], Option<Instant>)>,
    limit: Option<u8>,
    /// Which readings the resource monitor draws.
    charts: [bool; 9],
    minutes: usize,
    scenario: Option<String>,
    search: String,
    macro_open: usize,
    macro_name: Option<(usize, String)>,
    apps_listed: Option<Instant>,
    question: Option<Question>,
    seen_message: u64,
    message_at: Option<Instant>,
    /// Frames left until a tray start hides its window.
    hide_in: u8,
    off_screen: bool,
    quitting: bool,
    tray: Option<TrayIcon>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, read_only: bool, calls: Option<gmatrix::system::Calls>, start_hidden: bool, start: (Page, device::Tab)) -> Self {
        theme::install(&cc.egui_ctx);
        let ctx = cc.egui_ctx.clone();
        let service = gmatrix::service::start(read_only, move || ctx.request_repaint());
        let tray = build_tray(&service, &cc.egui_ctx);
        if let Some(calls) = calls {
            let (handle, repaint) = (service.clone(), cc.egui_ctx.clone());
            std::thread::spawn(move || {
                while let Some(call) = calls.next() {
                    match call {
                        gmatrix::system::Call::Open => handle.request_open(),
                        gmatrix::system::Call::Quit => QUIT.store(true, std::sync::atomic::Ordering::Relaxed),
                    }
                    repaint.request_repaint();
                }
            });
        }
        let watched = (!read_only).then(|| service.clone());
        let app = Self::with_service(service, tray, start_hidden, start);
        if let Some(service) = watched {
            app.newer.watch(service, cc.egui_ctx.clone());
        }
        app
    }

    fn with_service(service: Handle, tray: Option<TrayIcon>, start_hidden: bool, (page, tab): (Page, device::Tab)) -> Self {
        Self {
            service,
            snap: Snapshot::default(),
            page,
            tab,
            display_tab: 0,
            aura_tab: 0,
            lights_from: Page::System,
            narrow: false,
            sound: Default::default(),
            photo: None,
            covers: Default::default(),
            recording_since: None,
            trying: None,
            settings_tab: std::env::args().any(|a| a == "--page=settings:updates") as u8,
            manual: Default::default(),
            monitor: Default::default(),
            center: Default::default(),
            newer: Default::default(),
            gear: Default::default(),
            on_top: false,
            light: None,
            accent: None,
            limit: None,
            charts: [false, true, true, false, false, true, false, false, false],
            minutes: 1,
            scenario: None,
            search: String::new(),
            macro_open: 0,
            macro_name: None,
            apps_listed: None,
            question: None,
            seen_message: 0,
            message_at: None,
            // eframe always shows the window after its first frame, so hiding has to wait for that.
            hide_in: if start_hidden { 3 } else { 0 },
            off_screen: start_hidden,
            quitting: false,
            tray,
        }
    }

    fn send(&self, command: Command) {
        self.service.send(command);
    }
    fn profile(&self, id: u32) -> Option<&Profile> {
        self.snap.config.profile(id)
    }

    fn rail(&mut self, ui: &mut egui::Ui) {
        let r = ui.max_rect();
        let menu = Rect::from_center_size(pos2(r.left() + 18.0, r.top() + 18.0), vec2(28.0, 28.0));
        let response = ui.interact(menu, Id::unique("menu"), Sense::click());
        let hot = motion::heat(ui, &response);
        icons::draw_scaled(ui.painter(), menu.center(), 16.0, 1.0 + hot * 0.12, Icon::Menu, widgets::mix(SOFT, TEXT, hot));
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Shorten menu"));
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.narrow = !self.narrow;
        }
        let mark = ui.painter().add(egui::Shape::Noop);
        let edge = ui.painter().add(egui::Shape::Noop);
        let mark = [mark, edge];
        let mut y = r.top() + 36.0;
        let groups: [(&str, &[(Page, Icon)]); 3] = [
            ("", &[(Page::Home, Icon::Home), (Page::Devices, Icon::Devices)]),
            ("Playground", &[(Page::Aura, Icon::Aura)]),
            (
                "Assistant",
                &[
                    (Page::Scenario, Icon::Profiles),
                    (Page::Macros, Icon::Macro),
                    (Page::Library, Icon::Library),
                    (Page::Display, Icon::Display),
                    (Page::Overlay, Icon::Gauge),
                ],
            ),
        ];
        for (name, items) in groups {
            if self.narrow && !name.is_empty() {
                ui.painter().line_segment([pos2(r.left() + 9.0, y + 14.0), pos2(r.right() - 9.0, y + 14.0)], Stroke::new(1.0, LINE));
                y += 28.0;
            } else if !name.is_empty() {
                widgets::text(ui.painter(), pos2(r.left() + 8.0, y + 14.0), Align2::LEFT_CENTER, name, font(12.0), MUTED);
                y += 28.0;
            }
            for (page, icon) in items {
                self.rail_item(ui, y, *page, *icon, mark);
                y += 31.5;
            }
        }
        let y = (r.bottom() - 72.0).max(y + 10.0);
        ui.painter().line_segment([pos2(r.left() + 9.0, y - 10.0), pos2(r.right() - 9.0, y - 10.0)], Stroke::new(1.0, LINE));
        self.rail_item(ui, y, Page::Features, Icon::Features, mark);
        self.rail_item(ui, y + 31.5, Page::Settings, Icon::Settings, mark);
    }

    fn rail_item(&mut self, ui: &mut egui::Ui, y: f32, page: Page, icon: Icon, mark: [egui::layers::ShapeIdx; 2]) {
        let all = ui.max_rect();
        let r = Rect::from_min_size(pos2(all.left(), y), vec2(all.width(), 31.5));
        let response = ui.interact(r, Id::unique(("rail", page.title())), Sense::click());
        let under_home = page == Page::Home && matches!(self.page, Page::System | Page::Manual)
            || page == self.lights_from.rail() && self.page == Page::Lights
            || page == Page::Devices && self.page == Page::Gear;
        let selected = self.page == page || under_home;
        let (hot, push) = (motion::heat(ui, &response), motion::press(ui, &response));
        let p = ui.painter();
        if selected {
            // The mark slides here from the page that was open before.
            let top = all.top() + motion::glide(ui.ctx(), Id::unique("rail mark"), r.top() - all.top(), 18.0, 0.4);
            let band = Rect::from_min_size(pos2(r.left(), top), r.size());
            let red = tone(112, 22, 30);
            p.set(mark[0], widgets::shade(band, [red, RAIL, RAIL, red]));
            p.set(mark[1], egui::Shape::rect_filled(Rect::from_min_size(band.min, vec2(3.0, band.height())), 0.0, accent()));
        } else if hot > 0.0 {
            widgets::across(p, r, widgets::mix(RAIL, Color32::from_rgb(54, 54, 54), hot), RAIL);
        }
        let ink = if selected { TEXT } else { widgets::mix(SOFT, TEXT, hot) };
        icons::draw_scaled(p, r.left_center() + vec2(18.0, 0.0), 17.0, 1.0 + hot * 0.1 - push * 0.15, icon, ink);
        if all.width() > 150.0 {
            widgets::text(p, r.left_center() + vec2(39.0, 0.0), Align2::LEFT_CENTER, page.title(), font(13.0), ink);
        }
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, selected, page.title()));
        if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            self.page = page;
        }
    }

    /// The top right: temperatures, and the switch for the readings on top of other apps.
    fn corner(&mut self, ui: &mut egui::Ui) {
        let all = ui.max_rect();
        let r = Rect::from_min_size(pos2(all.right() - 126.0, all.top() + 11.0), vec2(104.0, 28.0));
        let response = ui.interact(r, Id::unique("corner"), Sense::click());
        let on = self.snap.overlay;
        let (hot, push) = (motion::heat(ui, &response), motion::press(ui, &response));
        let lit = motion::ease(ui.ctx(), response.id.with("on"), on);
        let p = ui.painter();
        let r = r.translate(vec2(0.0, push));
        let fill = widgets::mix(widgets::mix(RAIL, Color32::from_rgb(44, 44, 44), hot), tone(74, 18, 25), lit);
        widgets::tag(p, r, fill, Stroke::new(1.0, widgets::mix(widgets::mix(LINE, SOFT, hot), accent(), lit)));
        let ink = widgets::mix(SOFT, TEXT, hot.max(lit));
        icons::draw_scaled(p, r.left_center() + vec2(18.0, 0.0), 15.0, 1.0 + hot * 0.1, Icon::Gauge, ink);
        widgets::text(p, r.left_center() + vec2(32.0, 0.0), Align2::LEFT_CENTER, "Monitor", font(12.5), ink);
        let lamp = r.right_center() - vec2(13.0, 0.0);
        p.circle_filled(lamp, 6.0, accent().gamma_multiply(0.3 * lit));
        p.circle_filled(lamp, 3.0, widgets::mix(MUTED, accent(), lit));
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Switch, true, on, "Show readings on screen"));
        let response = response.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Show live readings on top of games and apps");
        if response.clicked() {
            self.send(Command::SetOverlay(!on));
        }
        // Home shows these already, and Manual mode needs the room.
        if matches!(self.page, Page::Home | Page::Manual) || !self.snap.ready {
            return;
        }
        let mut x = r.left() - 18.0;
        let gpu = self.snap.gpu.as_ref().map(|g| g.temp).filter(|t| *t > 0);
        for (name, temp) in [("GPU", gpu), ("CPU", self.snap.cpu_temp.map(u32::from))] {
            let Some(temp) = temp.filter(|t| *t > 0) else { continue };
            let color = if temp >= 90 { WARN } else { TEXT };
            let y = all.top() + 25.0;
            x = widgets::text(ui.painter(), pos2(x, y), Align2::RIGHT_CENTER, format!("{temp}\u{b0}C"), bold(13.0), color).left() - 6.0;
            x = widgets::text(ui.painter(), pos2(x, y), Align2::RIGHT_CENTER, name, font(12.0), MUTED).left() - 16.0;
        }
    }

    /// The page heading, with a back arrow on inner pages.
    fn heading(&mut self, ui: &mut egui::Ui) {
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::hover());
        let inner = matches!(self.page, Page::System | Page::Manual | Page::Lights | Page::Gear);
        let mut x = r.left() + 3.0;
        if inner {
            let back = Rect::from_center_size(pos2(x + 8.0, r.center().y), vec2(26.0, 26.0));
            let response = ui.interact(back, Id::unique("back"), Sense::click());
            let hot = motion::heat(ui, &response);
            let color = widgets::mix(SOFT, TEXT, hot);
            let c = back.center() - vec2(hot * 3.0, 0.0);
            let arrow = vec![c + vec2(3.0, -6.0), c + vec2(-3.0, 0.0), c + vec2(3.0, 6.0)];
            ui.painter().add(egui::Shape::line(arrow, Stroke::new(1.5, color)));
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Back"));
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.page = match self.page {
                    Page::Lights => self.lights_from,
                    Page::Gear => Page::Devices,
                    _ => Page::Home,
                };
            }
            x += 32.0;
        }
        let (name, font) = if self.page == Page::System { (short_model(&self.snap.model), wide(15.0)) } else { (self.page.title().into(), bold(19.0)) };
        widgets::text(ui.painter(), pos2(x, r.center().y), Align2::LEFT_CENTER, name, font, TEXT);
        if self.page == Page::Manual && self.snap.ready {
            self.manual_choice(ui, Rect::from_min_max(pos2(r.right() - 354.0, r.top() + 11.0), pos2(r.right() - 120.0, r.bottom() - 11.0)));
        }
    }

    /// A slim line at the bottom for warnings and results.
    fn status(&mut self, ui: &mut egui::Ui) {
        if self.snap.message.number != self.seen_message {
            self.seen_message = self.snap.message.number;
            self.message_at = Some(Instant::now());
        }
        let message = &self.snap.message;
        let fresh = self.message_at.is_some_and(|t| t.elapsed().as_secs_f32() < if message.error { 12.0 } else { 5.0 });
        let (line, color) = if fresh {
            (message.text.clone(), if message.error { Color32::from_rgb(255, 120, 120) } else { TEXT })
        } else if let Some(e) = &self.snap.driver_error {
            (format!("{e} Install it from the ASUS support page for your model."), Color32::from_rgb(255, 120, 120))
        } else if self.snap.read_only {
            ("Read-only mode. You can look around, but nothing on the laptop will change.".into(), WARN)
        } else if let Some(rival) = self.snap.rival {
            (format!("{rival} is also running. Close it, or the two apps may undo each other's settings."), WARN)
        } else if self.snap.restart_pending {
            ("Restart the laptop to finish the graphics change.".into(), WARN)
        } else if let Some(game) = &self.snap.running_game {
            (format!("{game} is running with its own profile."), SOFT)
        } else {
            return;
        };
        let r = ui.max_rect();
        ui.multiply_opacity(motion::enter(ui.ctx(), Id::unique("status"), &line));
        ui.painter().rect_filled(r, 0.0, RAIL);
        ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(3.0, r.height())), 0.0, color);
        widgets::short(ui.painter(), r.left_center() + vec2(16.0, 0.0), Align2::LEFT_CENTER, &line, font(12.5), color, r.width() - 30.0);
    }

    fn ask(&mut self, ctx: &egui::Context) {
        let Some(question) = self.question.clone() else { return };
        let app = if let Question::StopApp(app) = &question { app.name.clone() } else { String::new() };
        let stop_one = format!("Stop {app}?");
        let memory = if let Question::GraphicsMemory(_, name) = &question { format!("Set the graphics memory to {name}?") } else { String::new() };
        let (heading, body, action) = match &question {
            Question::GraphicsMemory(..) => (
                memory.as_str(),
                "The rest of the laptop's memory gets smaller by this much. It takes effect after a restart.",
                "Change size",
            ),
            Question::StopApp(_) => (stop_one.as_str(), "Anything you have not saved in it is lost.", "Stop app"),
            Question::StopGpuApps => (
                "Stop all apps using the GPU?",
                "Every app in the list marked GPU closes at once. Anything you have not saved in them is lost.",
                "Stop all",
            ),
            Question::StopServices => (
                "Stop ASUS's background services?",
                "Armoury Crate and MyASUS will not work until you start them again. Windows asks for your approval next.",
                "Stop services",
            ),
            Question::RemoveManual(_) => ("Remove this manual mode?", "Its fan curves and power settings are deleted.", "Remove"),
            Question::RemoveMacro(_) => ("Remove this macro?", "Keys that play it stop doing anything.", "Remove"),
            Question::Gpu(GpuMode::Eco) => (
                "Turn off the dedicated GPU?",
                "Save your work and close games and 3D apps first. Apps using the dedicated GPU may close, and screens connected to it will go dark.",
                "Turn off GPU",
            ),
            Question::Gpu(GpuMode::Standard) if self.snap.gpu_mode == Some(GpuMode::Eco) => (
                "Turn the dedicated GPU back on?",
                "The screen may flicker for a few seconds.",
                "Turn on GPU",
            ),
            Question::Gpu(GpuMode::Ultimate) => (
                "Switch to Ultimate?",
                "The screen will run on the dedicated GPU after a restart. The battery drains faster in this mode.",
                "Switch to Ultimate",
            ),
            Question::Gpu(_) => (
                "Switch to Standard?",
                "The screen will run on the integrated GPU after a restart.",
                "Switch to Standard",
            ),
            Question::Restart => ("Restart now?", "Save your work first. The laptop restarts 5 seconds after you confirm.", "Restart"),
        };
        let mut choice = None;
        let modal = Modal::new(Id::unique("question")).show(ctx, |ui| {
            ui.set_width(400.0);
            ui.add_space(4.0);
            ui.label(RichText::new(heading).font(bold(17.0)));
            ui.add_space(4.0);
            ui.label(RichText::new(body).color(MUTED));
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                if widgets::main_button(ui, action).clicked() {
                    choice = Some(true);
                }
                if widgets::button(ui, "Cancel").clicked() {
                    choice = Some(false);
                }
            });
        });
        if modal.should_close() {
            choice = choice.or(Some(false));
        }
        if let Some(yes) = choice {
            self.question = None;
            if yes {
                self.service.send(match question {
                    Question::Gpu(mode) => Command::SetGpu(mode),
                    Question::GraphicsMemory(choice, _) => Command::SetExtra(gmatrix::service::Extra::GraphicsMemory(choice)),
                    Question::Restart => Command::Restart,
                    Question::StopApp(app) => Command::StopApp(app),
                    Question::StopGpuApps => Command::StopGpuApps,
                    Question::StopServices => Command::StopAsusServices,
                    Question::RemoveManual(id) => Command::RemoveManual(id),
                    Question::RemoveMacro(i) => Command::RemoveMacro(i),
                });
            }
        }
    }
}

impl eframe::App for App {
    // Runs even while the window is hidden in the tray.
    fn logic(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        if self.hide_in > 0 {
            self.hide_in -= 1;
            if self.hide_in == 0 {
                self.service.set_visible(false);
                ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            }
            ctx.request_repaint();
        }
        if self.service.take_open_request() {
            self.hide_in = 0;
            self.service.set_visible(true);
            if std::mem::take(&mut self.off_screen) {
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos2(120.0, 80.0)));
            }
            ctx.send_viewport_cmd(ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        if QUIT.load(std::sync::atomic::Ordering::Relaxed) {
            self.quitting = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
        }
        let closing = ctx.input(|i| i.viewport().close_requested());
        if closing && !self.quitting && self.snap.config.close_to_tray && self.tray.is_some() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(ViewportCommand::Visible(false));
            self.service.set_visible(false);
        } else if closing {
            self.service.send(Command::Quit);
            // Lets the service close the monitor window first.
            std::thread::sleep(std::time::Duration::from_millis(600));
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.draw(ui);
    }
}

impl App {
    fn draw(&mut self, ui: &mut egui::Ui) {
        self.snap = self.service.snapshot();
        if self.accent.is_some_and(|(color, sent)| sent.is_some_and(|t| color == self.snap.config.accent || t.elapsed().as_secs() >= 2)) {
            self.accent = None;
        }
        if self.snap.ready {
            theme::set_accent(ui.ctx(), self.accent.map_or(self.snap.config.accent, |a| a.0));
        }
        if self.snap.config.always_on_top != self.on_top {
            self.on_top = self.snap.config.always_on_top;
            let level = if self.on_top { egui::WindowLevel::AlwaysOnTop } else { egui::WindowLevel::Normal };
            ui.ctx().send_viewport_cmd(ViewportCommand::WindowLevel(level));
        }
        let ctx = ui.ctx().clone();
        Panel::left("navigation")
            .exact_size(motion::glide(&ctx, Id::unique("rail width"), if self.narrow { 42.0 } else { 186.0 }, 18.0, 0.5))
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(RAIL))
            .show(ui, |ui| self.rail(ui));
        Panel::bottom("status")
            .exact_size(26.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().fill(BACK))
            .show(ui, |ui| self.status(ui));
        CentralPanel::default().frame(Frame::new().fill(BACK)).show(ui, |ui| {
            let all = ui.max_rect();
            widgets::glow(ui.painter(), all);
            self.corner(ui);
            let inner = Rect::from_min_max(all.min + vec2(24.0, 0.0), all.max - vec2(22.0, 6.0));
            let shown = motion::enter(&ctx, Id::unique("page"), self.page as u8);
            // Only the picture moves. The controls stay in place, so a quick click is not lost.
            let slide = egui::emath::TSTransform::from_translation(vec2(0.0, (1.0 - shown) * 14.0));
            ui.with_visual_transform(slide, |ui| ui.scope_builder(UiBuilder::new().max_rect(inner), |ui| {
                ui.multiply_opacity(shown);
                ui.set_clip_rect(all);
                self.heading(ui);
                if !self.snap.ready {
                    widgets::muted(ui, "Reading your laptop\u{2026}");
                    return;
                }
                if self.page == Page::Home {
                    return self.home(ui);
                }
                egui::ScrollArea::vertical().id_salt((self.page.title(), self.tab as u8)).auto_shrink(false).show(ui, |ui| {
                    ui.set_width(ui.available_width() - 12.0);
                    match self.page {
                        Page::Home => {}
                        Page::System => self.system(ui),
                        Page::Manual => self.manual_mode(ui),
                        Page::Lights => self.light_settings(ui),
                        Page::Overlay => self.overlay_page(ui),
                        Page::Devices => self.devices(ui),
                        Page::Gear => self.gear_page(ui),
                        Page::Aura => self.aura(ui),
                        Page::Scenario => self.scenarios(ui),
                        Page::Macros => self.macros(ui),
                        Page::Library => self.library(ui),
                        Page::Display => self.display(ui),
                        Page::Features => self.features(ui),
                        Page::Settings => self.settings(ui),
                    }
                    ui.add_space(14.0);
                });
            }));
        });
        self.ask(&ctx);
        self.offer_new_version(&ctx);
    }
}

/// "ROG Strix G16 G614PH" becomes "ROG STRIX G16".
fn short_model(model: &str) -> String {
    let words: Vec<&str> = model.split(' ').collect();
    let coded = words.last().is_some_and(|w| w.len() >= 5 && w.chars().any(|c| c.is_ascii_digit()));
    let kept = if coded && words.len() > 2 { &words[..words.len() - 1] } else { &words[..] };
    kept.join(" ").to_uppercase()
}

static QUIT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn build_tray(service: &Handle, ctx: &egui::Context) -> Option<TrayIcon> {
    let menu = Menu::new();
    menu.append(&MenuItem::with_id("open", "Open GMatrix", true, None)).ok()?;
    menu.append(&PredefinedMenuItem::separator()).ok()?;
    for mode in gmatrix::tuning::Profile::built_in() {
        menu.append(&MenuItem::with_id(mode.id.to_string(), format!("{} mode", mode.name), true, None)).ok()?;
    }
    menu.append(&PredefinedMenuItem::separator()).ok()?;
    menu.append(&MenuItem::with_id("overlay", "Real-time monitor", true, None)).ok()?;
    menu.append(&PredefinedMenuItem::separator()).ok()?;
    menu.append(&MenuItem::with_id("quit", "Quit", true, None)).ok()?;

    let (handle, repaint) = (service.clone(), ctx.clone());
    MenuEvent::set_event_handler(Some(std::sync::Arc::new(move |event: MenuEvent| {
        match event.id.0.as_str() {
            "open" => handle.request_open(),
            "quit" => QUIT.store(true, std::sync::atomic::Ordering::Relaxed),
            "overlay" => handle.send(Command::SetOverlay(!handle.snapshot().overlay)),
            id => {
                if let Ok(id) = id.parse() {
                    handle.send(Command::SetMode(id));
                }
            }
        }
        repaint.request_repaint();
    })));
    let (handle, repaint) = (service.clone(), ctx.clone());
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
            handle.request_open();
            repaint.request_repaint();
        }
    }));
    TrayIconBuilder::new()
        .with_tooltip("GMatrix")
        .with_icon(tray_icon::Icon::from_rgba(crate::icon::rgba(32), 32, 32).ok()?)
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()
        .ok()
}
