//! Tells the user about a new version of GMatrix, and installs it if they want.
use super::{App, theme::*, updates::open, widgets::*};
use eframe::egui::{self, Id, Modal, RichText, Ui, ViewportCommand};
use gmatrix::{Result, release, service::Handle};
use std::{sync::{Arc, Mutex}, time::{Duration, Instant}};

const DAY: Duration = Duration::from_secs(24 * 3600);

#[derive(Clone, Default)]
pub enum Step {
    #[default]
    None,
    Installing,
    Failed(String),
    /// The new version waits for this one to close.
    Ready,
}

#[derive(Clone, Default)]
pub struct State {
    pub checking: bool,
    /// The last answer: a newer version, or none.
    pub found: Option<Result<Option<String>>>,
    pub step: Step,
}

#[derive(Clone, Default)]
pub struct NewVersion {
    pub state: Arc<Mutex<State>>,
    /// When the user last said "Later".
    later: Option<Instant>,
}

fn with<T>(state: &Mutex<State>, f: impl FnOnce(&mut State) -> T) -> T {
    f(&mut state.lock().unwrap_or_else(|e| e.into_inner()))
}
/// Returns false when GitHub could not be asked.
fn look(state: &Mutex<State>) -> bool {
    with(state, |s| s.checking = true);
    let found = release::check();
    let good = found.is_ok();
    with(state, |s| (s.checking, s.found) = (false, Some(found)));
    good
}

impl NewVersion {
    pub fn is_ready(&self) -> bool {
        with(&self.state, |s| matches!(s.step, Step::Ready))
    }
    pub fn is_installing(&self) -> bool {
        with(&self.state, |s| matches!(s.step, Step::Installing))
    }
    /// Looks once a day, unless that is turned off in the settings.
    pub fn watch(&self, service: Handle, repaint: impl Fn() + Send + 'static) {
        let state = self.state.clone();
        std::thread::spawn(move || {
            let mut next = Instant::now();
            loop {
                std::thread::sleep(Duration::from_secs(5));
                if Instant::now() < next {
                    continue;
                }
                let snap = service.snapshot();
                if snap.ready && snap.config.check_updates {
                    let good = look(&state);
                    next = Instant::now() + if good { DAY } else { Duration::from_secs(1800) };
                    repaint();
                }
            }
        });
    }
    fn look_now(&mut self, ctx: &egui::Context) {
        self.later = None;
        with(&self.state, |s| s.checking = true);
        let (state, ctx) = (self.state.clone(), ctx.clone());
        if !cfg!(test) {
            std::thread::spawn(move || {
                look(&state);
                ctx.request_repaint();
            });
        }
    }
    fn install(&self, version: String, ctx: &egui::Context) {
        with(&self.state, |s| s.step = Step::Installing);
        let (state, ctx) = (self.state.clone(), ctx.clone());
        if !cfg!(test) {
            std::thread::spawn(move || {
                let result = release::install(&version);
                with(&state, |s| s.step = result.map_or_else(Step::Failed, |()| Step::Ready));
                ctx.request_repaint();
            });
        }
    }
}

impl App {
    /// The question on top of the window.
    pub(super) fn offer_new_version(&mut self, ctx: &egui::Context) {
        let state = with(&self.newer.state, |s| s.clone());
        let Some(Ok(Some(version))) = state.found else { return };
        if matches!(state.step, Step::Ready) {
            self.quitting = true;
            ctx.send_viewport_cmd(ViewportCommand::Close);
            return;
        }
        let waiting = self.newer.later.is_some_and(|t| t.elapsed() < DAY);
        if self.question.is_some() || matches!(state.step, Step::None) && waiting {
            return;
        }
        let (mut later, mut install) = (false, false);
        let modal = Modal::new(Id::unique("new version")).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.add_space(4.0);
            let mut say = |heading: String, body: &str| {
                ui.label(RichText::new(heading).font(bold(17.0)));
                ui.add_space(4.0);
                ui.label(RichText::new(body).color(MUTED));
                ui.add_space(12.0);
            };
            match &state.step {
                Step::Installing => say(format!("Downloading GMatrix {version}\u{2026}"), "GMatrix closes and opens again by itself when it is done."),
                Step::Failed(why) => say("The update did not work".into(), why),
                _ => {
                    let body = format!("You have version {}. The update comes from GMatrix's page on GitHub and takes the place of this one. Your settings stay.", release::VERSION);
                    say(format!("GMatrix {version} is available. Update now?"), &body);
                }
            }
            if matches!(state.step, Step::Installing) {
                return;
            }
            let failed = matches!(state.step, Step::Failed(_));
            ui.horizontal(|ui| {
                install = main_button(ui, if failed { "Try again" } else { "Update now" }).clicked();
                later = button(ui, "Later").clicked();
                if button(ui, if failed { "Open GitHub" } else { "What's new" }).clicked() {
                    open(&release::page(&version));
                }
            });
        });
        if install {
            self.newer.install(version, ctx);
        } else if later || modal.should_close() && !matches!(state.step, Step::Installing) {
            self.newer.later = Some(Instant::now());
            with(&self.newer.state, |s| s.step = Step::None);
        }
    }

    /// The version line of the About page.
    pub(super) fn version_row(&mut self, ui: &mut Ui) {
        let state = with(&self.newer.state, |s| s.clone());
        let news = match &state.found {
            _ if state.checking => "Looking for a new version\u{2026}".into(),
            Some(Ok(Some(new))) => format!("Version {new} is available."),
            Some(Ok(None)) => "This is the newest version.".into(),
            Some(Err(e)) => e.clone(),
            None => String::new(),
        };
        let about = format!("Version {}. {news}", release::VERSION);
        if row(ui, "GMatrix", &about, 170.0, |ui| ui.add_enabled_ui(!state.checking, |ui| button(ui, "Check for updates")).inner.clicked()) {
            self.newer.look_now(ui.ctx());
        }
    }
}
