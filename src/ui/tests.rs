//! Drives the real window code without a window: clicks things by name and
//! checks which commands reach the service. Nothing here touches the laptop.
use super::*;
use eframe::egui::{Event, Modifiers, PointerButton, Pos2, RawInput};
use gmatrix::{
    aura::{Effect, Hotkey, Lights, Others},
    config::{Action, Game},
    fans::{Curve, Fan, Mode},
    input::{Input, Macro, Step},
    overlay::Preset,
    updates::{Item, Status, Updates},
    service::{Extra, Extras, Sample},
    tuning,
    visual::Visual,
};
use std::sync::mpsc::Receiver;

struct Window {
    ctx: egui::Context,
    app: App,
    inbox: Receiver<Command>,
    names: Vec<(String, Rect)>,
    time: f64,
}

fn laptop() -> Snapshot {
    let mut s = Snapshot { ready: true, model: "ROG Strix G16 G614PH".into(), mode_supported: true, lights: Lights::Zones, ..Default::default() };
    (s.gpu_boost, s.gpu_temp_target, s.charge_limit_supported) = (true, true, true);
    s.power = tuning::PowerControls { cpu: true, fast: true, shared: false };
    s.gpu_choices = GpuMode::ALL.to_vec();
    s.gpu_mode = Some(GpuMode::Standard);
    s.overdrive = Some(true);
    s.boot_sound = Some(false);
    s.fn_lock = Some(false);
    s.screen_brightness = Some(50);
    s.speaker = Some(Default::default());
    s.boost = Some(false);
    s.services = vec![("ASUSOptimization", true)];
    s.history = [Sample { cpu_temp: 60.0, ..Default::default() }; 20].into();
    s.panel = Some(gmatrix::display::Panel { hz: 240, rates: vec![60, 240], ..Default::default() });
    s.apps = vec![processes::App { name: "game.exe".into(), pids: vec![1], memory: 1 << 30, on_gpu: true }];
    for mode in Mode::ALL {
        for fan in Fan::ALL {
            s.factory.insert((mode, fan), Curve([20, 20, 25, 30, 45, 50, 95, 95]));
        }
    }
    s.other_lights = Others::Bar;
    s.extras = Extras {
        optimal_brightness: Some(0),
        link_saving_off: Some(false),
        standby_network_off: Some(true),
        nvidia_services: true,
        tells_charger: true,
        hibernate_after: Some(0),
        ..Default::default()
    };
    s.gear = ["ROG Strix Impact III Wireless", "ROG Keris II Origin (Wired)", "ROG Azoth", "ROG Delta II", "ROG Cetra SpeedNova", "ROG Balteus Qi"].map(gmatrix::gear::example).to_vec();
    s.config.games = vec![Game { name: "Quest".into(), launch: "q".into(), path: "q".into(), ..Default::default() }];
    let step = |down| Step { wait_ms: 5, input: Input::Key(65), down };
    s.config.macros = vec![Macro { name: "Hi".into(), steps: vec![step(true), step(false)] }];
    s
}

impl Window {
    fn open(page: Page, tab: device::Tab, snapshot: Snapshot) -> Self {
        let ctx = egui::Context::default();
        theme::install(&ctx);
        ctx.enable_accesskit();
        let (service, inbox) = Handle::detached(snapshot);
        let app = App::with_service(service, (page, tab));
        let mut w = Self { ctx, app, inbox, names: vec![], time: 0.0 };
        (0..3).for_each(|_| w.frame(vec![]));
        w
    }
    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.1;
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280.0, 1600.0));
        let input = RawInput { screen_rect: Some(screen), time: Some(self.time), events, focused: true, ..Default::default() };
        let mut output = self.ctx.run_ui(input, |ui| self.app.draw(ui));
        if let Some(update) = output.platform_output.accesskit_update.take() {
            let named = update.nodes.iter().filter_map(|(_, n)| {
                let b = n.bounds()?;
                let name = n.label().or(n.value())?.to_string();
                Some((name, Rect::from_min_max(pos2(b.x0 as f32, b.y0 as f32), pos2(b.x1 as f32, b.y1 as f32))))
            });
            self.names = named.collect();
        }
        output.drop_without_applying_deltas();
    }
    fn at(&self, name: &str) -> Pos2 {
        let found = self.names.iter().rev().find(|(n, _)| n == name);
        found.unwrap_or_else(|| panic!("no {name:?} among {:?}", self.names)).1.center()
    }
    fn button(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Modifiers::default() }
    }
    fn drag(&mut self, from: Pos2, to: Pos2) {
        self.frame(vec![Event::PointerMoved(from)]);
        self.frame(vec![Self::button(from, true)]);
        for i in 1..=4 {
            self.frame(vec![Event::PointerMoved(from + (to - from) * (i as f32 / 4.0))]);
        }
        self.frame(vec![Self::button(to, false)]);
        self.frame(vec![]);
    }
    fn click(&mut self, name: &str) {
        let at = self.at(name);
        self.drag(at, at);
    }
    fn sent(&self) -> Vec<Command> {
        self.inbox.try_iter().filter(|c| !matches!(c, Command::ListApps)).collect()
    }
    fn only(&self) -> Command {
        let mut sent = self.sent();
        assert_eq!(sent.len(), 1, "{sent:?}");
        sent.remove(0)
    }
}
const NONE: device::Tab = device::Tab::Configuration;

#[test]
fn home_switches_modes_and_navigates() {
    let mut w = Window::open(Page::Home, NONE, laptop());
    for (name, id) in [("Silent", tuning::SILENT), ("Turbo", tuning::TURBO), ("Manual", tuning::FIRST_MANUAL), ("Windows\u{ae}", tuning::WINDOWS)] {
        w.click(name);
        assert!(matches!(w.only(), Command::SetMode(m) if m == id));
    }
    w.click("System Settings");
    assert_eq!(w.app.page, Page::System);
    w.click("Back");
    w.click("Edit Manual Mode");
    assert_eq!(w.app.page, Page::Manual);
    w.click("Macros");
    assert_eq!(w.app.page, Page::Macros);
}

#[test]
fn dragging_a_fan_point_and_saving_sends_the_curve() {
    let mut w = Window::open(Page::Manual, NONE, laptop());
    // Every fan is on the page at once.
    for name in ["GPU Fan speed at 60 degrees", "3rd Fan speed at 60 degrees", "Dynamic Boost", "SPL (sustained power)"] {
        w.at(name);
    }
    let from = w.at("CPU Fan speed at 60 degrees");
    w.drag(from, from - vec2(0.0, 60.0));
    assert!(w.sent().is_empty(), "nothing is sent before saving");
    w.click("Save");
    let Command::SaveProfile(p) = w.only() else { panic!() };
    let curve = p.tuning.curves[0].expect("the curve is set").0;
    assert!(curve[3] > 30 && curve.is_sorted(), "{curve:?}");
    assert_eq!(p.id, tuning::FIRST_MANUAL);
    w.click("Undo");
    w.click("Apply");
    assert!(matches!(w.only(), Command::SetMode(tuning::FIRST_MANUAL)));
}

#[test]
fn power_limits_stay_in_order() {
    let mut w = Window::open(Page::Manual, NONE, laptop());
    w.click("Set my own processor power limits");
    let at = w.at("SPL (sustained power)");
    w.drag(at, at + vec2(400.0, 0.0));
    w.click("Apply");
    let sent = w.sent();
    let [Command::SaveProfile(p), Command::SetMode(_)] = &sent[..] else { panic!("{sent:?}") };
    let [spl, sppt, fppt] = p.tuning.cpu.unwrap();
    assert_eq!(spl, *tuning::SUSTAINED.end());
    assert!(spl <= sppt && sppt <= fppt);
}

#[test]
fn switches_send_the_opposite_state() {
    let mut w = Window::open(Page::System, NONE, laptop());
    w.click("Panel Overdrive");
    assert!(matches!(w.only(), Command::SetOverdrive(false)));
    w.click("Boot Up Sound");
    assert!(matches!(w.only(), Command::SetBootSound(true)));
    w.click("Win Key");
    assert!(matches!(w.only(), Command::SetWindowsKeyLock(true)));
}

#[test]
fn risky_actions_ask_first() {
    let mut w = Window::open(Page::System, device::Tab::Gpu, laptop());
    for (name, confirm) in [("Eco Mode", "Turn off GPU"), ("Ultimate", "Switch to Ultimate"), ("Stop", "Stop app")] {
        w.click(name);
        assert!(w.sent().is_empty(), "{name} must ask");
        w.click("Cancel");
        assert!(w.sent().is_empty(), "{name} was cancelled");
        w.click(name);
        w.click(confirm);
        w.only();
    }
    let mut w = Window::open(Page::Features, NONE, laptop());
    w.click("Stop");
    assert!(w.sent().is_empty());
    w.click("Stop services");
    assert!(matches!(w.only(), Command::StopAsusServices));
}

#[test]
fn lighting_is_sent_once_after_the_mouse_is_released() {
    let mut w = Window::open(Page::Aura, NONE, laptop());
    w.click("Aura Effects");
    w.click("Rainbow");
    assert!(matches!(w.only(), Command::SetLighting(l) if l.effect == Effect::Rainbow));
    let at = w.at("BRIGHTNESS");
    w.drag(at, at + vec2(600.0, 0.0));
    assert!(matches!(w.only(), Command::SetLighting(l) if l.brightness == 3));
}

#[test]
fn dropdowns_and_presets_work() {
    let mut w = Window::open(Page::Display, NONE, laptop());
    w.click("Vivid");
    assert!(matches!(w.only(), Command::SetVisual(Visual::Vivid)));
    let mut w = Window::open(Page::Scenario, NONE, laptop());
    w.click("Turn off the Windows key");
    assert!(matches!(w.only(), Command::UpdateGame(g) if g.lock_windows_key));
    let mut w = Window::open(Page::System, device::Tab::Keys, laptop());
    w.click("Next operating mode");
    w.click("Mute sound");
    assert!(matches!(w.only(), Command::SetAction(Hotkey::NextMode, Action::MuteSound)));
}

#[test]
fn the_light_bar_has_its_own_states() {
    let mut w = Window::open(Page::Lights, NONE, laptop());
    // The last of the two is the light bar's.
    w.click("Sleep");
    assert!(matches!(w.only(), Command::SetLighting(l) if l.states.sleep && l.others.is_some_and(|o| !o.sleep && o.awake)));
    let mut w = Window::open(Page::Lights, NONE, Snapshot { other_lights: Others::None, ..laptop() });
    w.click("Battery");
    assert!(matches!(w.only(), Command::SetLighting(l) if !l.states.battery && l.others.is_none()));
    let at = w.names.iter().rev().find(|(n, _)| n == "Never").unwrap().1.center();
    w.drag(at, at);
    w.click("1 minute");
    assert!(matches!(w.only(), Command::SetLightTimeouts([0, 60])));
}

#[test]
fn the_other_page_shows_only_what_the_laptop_has() {
    let mut w = Window::open(Page::System, device::Tab::Other, laptop());
    w.click("Keep the GPU off on a USB-C charger");
    assert!(matches!(w.only(), Command::SetExtra(Extra::EcoOnUsbC(true))));
    w.click("Turn off the network in Modern Standby");
    assert!(matches!(w.only(), Command::SetExtra(Extra::StandbyNetworkOff(false))));
    let w = Window::open(Page::System, device::Tab::Other, Snapshot { ready: true, ..Default::default() });
    let has = |name: &str| w.names.iter().any(|(n, _)| n == name);
    assert!(has("Automatic clamshell mode") && !has("Boot sound") && !has("Keep the GPU off on a USB-C charger"));
}

#[test]
fn the_overlay_is_set_up_on_its_page() {
    let mut w = Window::open(Page::Overlay, NONE, laptop());
    let blocks = |w: &Window| w.app.monitor.settings.blocks;
    w.click("Complete");
    assert_eq!(blocks(&w), Preset::Complete.blocks());
    w.click("Clocks");
    w.click("Battery");
    assert!(!blocks(&w).clocks && blocks(&w).battery == gmatrix::overlay::Show::Always);
    w.click("Overlay only in games");
    assert!(w.app.monitor.settings.only_games && w.sent().is_empty(), "settings go to the monitor's file, not the service");
    w.click("Allow");
    assert!(matches!(w.only(), Command::CountFrames));
}

#[test]
fn the_update_center_lists_what_asus_offers() {
    let item = |title: &str, version: &str, installed: Option<&str>, status| Item::sample(title, version, installed, status);
    let mut w = Window::open(Page::Settings, NONE, laptop());
    assert!(!w.app.center.asked, "nothing is sent before the page is opened");
    w.click("Update Center");
    assert!(w.app.center.asked);
    let found = Updates {
        bios: vec![item("BIOS", "316", Some("310"), Status::New)],
        drivers: vec![item("Audio", "6.1", Some("6.1"), Status::Updated), item("NumberPad", "17.0", None, Status::NotHere)],
    };
    *w.app.center.found.lock().unwrap() = Some((Ok(found), None));
    w.frame(vec![]);
    let has = |w: &Window, name: &str| w.names.iter().any(|(n, _)| n == name);
    assert!(has(&w, "BIOS 316") && has(&w, "Audio 6.1") && !has(&w, "NumberPad 17.0"));
    w.click("BIOS 316");
    assert!(has(&w, "BIOS cannot be installed from here"), "this sample has no file");
    w.click("OK");
    w.click("Show drivers for parts this laptop does not have");
    assert!(has(&w, "NumberPad 17.0"));
    w.click("Refresh");
    assert!(w.app.center.found.lock().unwrap().is_none() && w.sent().is_empty());
    *w.app.center.found.lock().unwrap() = Some((Err("No connection.".into()), None));
    w.frame(vec![]);
    assert!(!has(&w, "BIOS 316"));
}

#[test]
fn an_update_is_installed_only_after_a_yes() {
    use gmatrix::install::{Outcome, Stage};
    let item = |title: &str, status| {
        let mut item = Item::sample(title, "2.0", Some("1.0"), status);
        (item.link, item.sha256) = ("https://dlcdnets.asus.com/a.exe".into(), "0".repeat(64));
        item
    };
    let has = |w: &Window, name: &str| w.names.iter().any(|(n, _)| n == name);
    let mut w = Window::open(Page::Settings, NONE, laptop());
    w.click("Update Center");
    let found = Updates { bios: vec![item("BIOS", Status::New)], drivers: vec![item("Audio", Status::New), item("Old", Status::Updated)] };
    *w.app.center.found.lock().unwrap() = Some((Ok(found), None));
    (0..3).for_each(|_| w.frame(vec![]));
    let job = w.app.center.job.clone();
    w.click("Audio 2.0");
    (0..3).for_each(|_| w.frame(vec![]));
    assert!(has(&w, "Update Audio now?") && job.lock().unwrap().is_none());
    w.click("Cancel");
    assert!(job.lock().unwrap().is_none(), "a no downloads nothing");
    // A BIOS needs the charger.
    w.app.service.edit(|s| (s.battery.plugged_in, s.battery.percent) = (false, Some(90)));
    w.click("BIOS 2.0");
    (0..3).for_each(|_| w.frame(vec![]));
    assert!(!has(&w, "Update now"));
    w.click("OK");
    w.app.service.edit(|s| s.battery.plugged_in = true);
    w.click("BIOS 2.0");
    (0..3).for_each(|_| w.frame(vec![]));
    w.click("Update now");
    assert_eq!(job.lock().unwrap().as_ref().unwrap().item.title, "BIOS");
    job.lock().unwrap().as_mut().unwrap().stage = Some(Stage::Downloading(1 << 20, Some(2 << 20)));
    (0..3).for_each(|_| w.frame(vec![]));
    assert!(has(&w, "1.0 MB of 2.0 MB") && has(&w, "Stop"));
    w.click("Audio 2.0");
    (0..3).for_each(|_| w.frame(vec![]));
    assert!(has(&w, "One update at a time"));
    w.click("OK");
    job.lock().unwrap().as_mut().unwrap().result = Some(Ok(Outcome::Finished));
    (0..3).for_each(|_| w.frame(vec![]));
    assert!(has(&w, "Restart now"));
    w.click("Close");
    assert!(job.lock().unwrap().is_none() && w.sent().is_empty());
}

#[test]
fn the_theme_color_can_be_chosen() {
    let mut w = Window::open(Page::Settings, NONE, laptop());
    for (name, color) in &theme::ACCENTS[1..] {
        w.click(name);
        assert!(matches!(w.only(), Command::SetAccent(c) if c == *color), "{name}");
    }
}

#[test]
fn a_new_version_is_offered_and_installed_only_when_asked() {
    use new_version::Step;
    let has = |w: &Window, name: &str| w.names.iter().any(|(n, _)| n == name);
    let mut w = Window::open(Page::Settings, NONE, laptop());
    assert!(!has(&w, "Update now"));
    let state = w.app.newer.state.clone();
    state.lock().unwrap().found = Some(Ok(None));
    w.frame(vec![]);
    assert!(!has(&w, "Update now"), "this is the newest");
    state.lock().unwrap().found = Some(Ok(Some("9.8.7".into())));
    (0..3).for_each(|_| w.frame(vec![]));
    assert!(has(&w, "GMatrix 9.8.7 is available. Update now?") && has(&w, "What's new"));
    w.click("Later");
    w.frame(vec![]);
    assert!(!has(&w, "Update now") && matches!(state.lock().unwrap().step, Step::None));
    w.click("About");
    w.click("Check for updates");
    assert!(state.lock().unwrap().checking);
    state.lock().unwrap().checking = false;
    (0..3).for_each(|_| w.frame(vec![]));
    w.click("Update now");
    (0..3).for_each(|_| w.frame(vec![]));
    assert!(matches!(state.lock().unwrap().step, Step::Installing) && !has(&w, "Later") && !w.app.quitting);
    state.lock().unwrap().step = Step::Failed("No space.".into());
    (0..3).for_each(|_| w.frame(vec![]));
    assert!(has(&w, "No space.") && has(&w, "Open GitHub"));
    w.click("Try again");
    state.lock().unwrap().step = Step::Ready;
    w.frame(vec![]);
    assert!(w.app.quitting, "it closes, so that the new one can start");
    assert!(w.sent().is_empty());
    let mut w = Window::open(Page::Settings, NONE, laptop());
    w.click("Look for new versions");
    assert!(matches!(w.only(), Command::SetCheckUpdates(false)));
}

/// Presses every control on every page. Skips those that open another program or a file window.
#[test]
fn nothing_crashes_when_everything_is_pressed() {
    let mut pages: Vec<_> = Page::ALL.iter().map(|(p, _)| (*p, NONE)).collect();
    pages.extend(device::Tab::ALL.iter().map(|(t, _)| (Page::System, *t)));
    let mut bare = Snapshot { ready: true, ..Default::default() };
    bare.message = Default::default();
    // One thread for each group of pages keeps this quick.
    std::thread::scope(|scope| {
        for snapshot in [laptop(), bare] {
            for group in pages.chunks(5) {
                let snapshot = snapshot.clone();
                scope.spawn(move || group.iter().for_each(|(page, tab)| press_everything(*page, *tab, &snapshot)));
            }
        }
    });
}

fn press_everything(page: Page, tab: device::Tab, snapshot: &Snapshot) {
    let mut w = Window::open(page, tab, snapshot.clone());
    let names: Vec<String> = w.names.iter().map(|n| n.0.clone()).collect();
    for name in names.iter().filter(|n| !n.ends_with('\u{2026}')) {
        (w.app.page, w.app.tab, w.app.question) = (page, tab, None);
        w.frame(vec![]);
        if w.names.iter().any(|(n, _)| n == name) {
            w.click(name);
        }
    }
}

#[test]
fn polished_pages_send_the_right_commands() {
    let mut w = Window::open(Page::System, device::Tab::Power, laptop());
    w.click("Balanced");
    assert!(matches!(w.only(), Command::SetChargeLimit(80)));

    let mut w = Window::open(Page::System, device::Tab::Audio, laptop());
    w.click("Mute speaker");
    assert!(matches!(w.only(), Command::SetVolume(gmatrix::audio::End::Speaker, level) if level.muted));

    w.click("Sound boost");
    assert!(matches!(w.only(), Command::SetBoost(true)));

    let mut w = Window::open(Page::Library, device::Tab::Audio, laptop());
    w.click("Play");
    assert!(matches!(w.only(), Command::Launch(game) if game == "q"));

    let mut w = Window::open(Page::Macros, device::Tab::Audio, laptop());
    w.click("Record new macro");
    assert!(matches!(w.only(), Command::StartRecording));

    let mut snapshot = laptop();
    snapshot.recording = Some(snapshot.config.macros[0].steps.clone());
    let mut w = Window::open(Page::Macros, device::Tab::Audio, snapshot);
    w.click("Stop and save");
    assert!(matches!(w.only(), Command::StopRecording));

    // The pages without anything to show.
    let mut empty = laptop();
    empty.config.games.clear();
    empty.config.macros.clear();
    empty.speaker = None;
    for (page, tab, name) in [(Page::Macros, device::Tab::Audio, "Record new macro"), (Page::Library, device::Tab::Audio, "Find Steam and Epic games")] {
        Window::open(page, tab, empty.clone()).at(name);
    }
    Window::open(Page::System, device::Tab::Audio, empty);
}

/// Opens every page as other laptops would show it.
#[test]
fn every_page_works_on_other_laptops() {
    let tuf = {
        let mut s = laptop();
        (s.model, s.lights) = ("ASUS TUF Gaming A15 FA507NV".into(), Lights::Firmware);
        s.gpu_choices = vec![GpuMode::Eco, GpuMode::Standard];
        s.gpu = Some(gmatrix::sensors::Gpu { name: "AMD Radeon RX 7600S".into(), load: 7, ..Default::default() });
        s
    };
    let zenbook = Snapshot { ready: true, model: "ASUS Zenbook 14 UX3405MA".into(), lights: Lights::Level, mode_supported: true, ..Default::default() };
    let bare = Snapshot { ready: true, driver_error: Some("The driver is missing.".into()), ..Default::default() };
    for snapshot in [tuf.clone(), zenbook.clone(), bare.clone()] {
        for tab in device::Tab::ALL.map(|t| t.0) {
            Window::open(Page::System, tab, snapshot.clone());
        }
        for page in [Page::Home, Page::Manual, Page::Aura, Page::Display, Page::Settings, Page::Lights, Page::Devices, Page::Features] {
            Window::open(page, NONE, snapshot.clone());
        }
    }
    let has = |w: &Window, name: &str| w.names.iter().any(|(n, _)| n == name);
    let mut w = Window::open(Page::System, device::Tab::Gpu, tuf.clone());
    assert!(!has(&w, "Ultimate"));
    w.click("Eco Mode");
    assert!(matches!(w.app.question, Some(Question::Gpu(GpuMode::Eco))));
    let mut w = Window::open(Page::System, device::Tab::Gpu, tuf.clone());
    w.click("Optimized");
    assert!(matches!(w.only(), Command::SetGpuOptimized(true)));
    let w = Window::open(Page::System, device::Tab::Lighting, tuf);
    assert!(has(&w, "Breathing") && has(&w, "Music Pulse") && !has(&w, "Rainbow") && !has(&w, "Four Zones"));
    let w = Window::open(Page::System, device::Tab::Lighting, zenbook);
    assert!(has(&w, "BRIGHTNESS") && !has(&w, "Static"));
}

#[test]
fn the_devices_page_shows_the_laptop_and_what_is_connected() {
    let mut s = laptop();
    s.gear.clear();
    s.devices = vec![(0x19B6, "N-KEY Device".into()), (0x1958, "ROG KERIS mouse".into())];
    let mut w = Window::open(Page::Devices, NONE, s.clone());
    assert_eq!((w.app.parts().0, w.app.parts().1.len()), (true, 1), "the laptop's own keyboard is not a connected device");
    w.click("Laptop keyboard");
    assert!(w.app.page == Page::System && w.app.tab == device::Tab::Lighting);
    s.devices.truncate(1);
    for page in [Page::Devices, Page::Home] {
        Window::open(page, NONE, s.clone());
    }
}

fn with_gear(name: &str) -> Snapshot {
    let mut s = laptop();
    s.gear.retain(|g| g.name == name);
    s.devices = vec![(0x19B6, "N-KEY Device".into()), (s.gear[0].product, "USB receiver".into())];
    s
}

#[test]
fn a_mouse_can_be_opened_and_set() {
    use gmatrix::gear::{Glow, What};
    const NAME: &str = "ROG Strix Impact III Wireless";
    for page in [Page::Home, Page::Devices] {
        let mut w = Window::open(page, NONE, with_gear(NAME));
        assert_eq!(w.app.parts().1.len(), 1, "it is not listed twice");
        w.click(NAME);
        assert!(w.app.page == Page::Gear);
        w.click("Back");
        assert!(w.app.page == Page::Devices);
    }
    let mut w = Window::open(Page::Gear, NONE, with_gear(NAME));
    w.click("Breathing");
    assert!(matches!(w.only(), Command::SetGearLight(id, None, light) if id == NAME && light.glow == Glow::Breathing));
    w.click("Angle snapping");
    assert!(matches!(w.only(), Command::SetGear(_, What::Snapping, 1)));
    let at = w.at("DPI stage 1");
    w.drag(at, at + vec2(2000.0, 0.0));
    assert!(matches!(w.only(), Command::SetGear(_, What::Dpi(0), 36_000)), "sent once, when the mouse is let go");
    w.click("Follow this laptop");
    assert!(matches!(w.only(), Command::SyncGear(_, true)));
}

#[test]
fn parts_of_a_mouse_have_their_own_light() {
    let mut w = Window::open(Page::Gear, NONE, with_gear("ROG Keris II Origin (Wired)"));
    w.click("Scroll wheel");
    w.click("Color Cycle");
    assert!(matches!(w.only(), Command::SetGearLight(_, Some(1), _)));
}

#[test]
fn aura_sync_switches_accessories() {
    let mut s = with_gear("ROG Delta II");
    let mut w = Window::open(Page::Aura, NONE, s.clone());
    w.click("ROG Delta II");
    assert!(matches!(w.only(), Command::SyncGear(id, true) if id == "ROG Delta II"));
    s.config.gear.entry(s.gear[0].model.clone()).or_default().synced = true;
    let mut w = Window::open(Page::Aura, NONE, s.clone());
    w.click("ROG Delta II");
    assert!(matches!(w.only(), Command::SyncGear(_, false)));
    let w = Window::open(Page::Gear, NONE, s.clone());
    assert!(!w.names.iter().any(|(n, _)| n == "Breathing"), "the laptop decides");
    s.gear[0].ready = false;
    Window::open(Page::Gear, NONE, s);
}

#[test]
fn every_accessory_page_can_be_pressed() {
    std::thread::scope(|scope| {
        for gear in laptop().gear {
            scope.spawn(move || press_everything(Page::Gear, NONE, &with_gear(&gear.name)));
        }
    });
}
