//! The background service. It is the only place that touches hardware: the window
//! sends it [`Command`]s and draws the [`Snapshot`]s it publishes.
use crate::{
    Result,
    acpi::{Acpi, Driver, Fitted, ReadOnly, id},
    admin,
    audio::{self, End, Level},
    boost,
    aura::{self, Effect, Hotkey, Lighting, Lights},
    events,
    firmware_light, fps,
    gear::{Gear, Hub, Light, Order, What},
    lamps, overlay,
    painter::{Painter, Scene},
    config::{Action, Config, Game},
    display::{self, Panel},
    fans::{self, Curve, Fan, Mode},
    gpu::{self, GpuMode, Situation, Step},
    hid,
    input::{self, Macro},
    laptop::Laptop,
    library, processes,
    sensors::{self, Battery, Cpu, Gpu, Sensors},
    system,
    tuning::{self, Limits, PowerControls, Profile, WINDOWS},
    visual::{self, Visual},
    windows_power::{self, PowerMode},
};
use std::{
    collections::{HashMap, VecDeque},
    io::Write,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::Child,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};
mod extras;
pub use extras::{Extra, Extras};

use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, UpdateKind};

/// Five minutes of readings.
pub const HISTORY: usize = 300;

#[derive(Clone, Debug)]
pub enum Command {
    SetMode(u32),
    /// Saves a profile and, if it is in use, applies it.
    SaveProfile(Profile),
    AddManual,
    RemoveManual(u32),
    SetAutoModes { plugged_in: Option<u32>, on_battery: Option<u32> },
    SetSyncPowerMode(bool),
    SetGpu(GpuMode),
    SetGpuOptimized(bool),
    Restart,
    SetRefreshRate(u32),
    SetPanelSaver(bool),
    SetOverdrive(bool),
    SetVisual(Visual),
    SetScreenBrightness(u8),
    SetBootSound(bool),
    /// True: the top row works as F1-F12 without holding Fn.
    SetFnLock(bool),
    SetWindowsKeyLock(bool),
    ToggleTouchpad,
    SetChargeLimit(u8),
    SetChargeFullOnce(bool),
    BatteryReport,
    SetLidAwake(bool),
    SetLighting(Lighting),
    /// A setting of a connected mouse, keyboard or headset, by its id.
    SetGear(String, What, i32),
    /// The light of one part of it, or of all.
    SetGearLight(String, Option<usize>, Light),
    /// Whether it follows the light of the laptop.
    SyncGear(String, bool),
    /// Seconds when plugged in and on battery; 0 is never.
    SetLightTimeouts([u32; 2]),
    SetExtra(Extra),
    SetVolume(End, Level),
    SetBoost(bool),
    ScanGames,
    AddGame(Game),
    UpdateGame(Game),
    RemoveGame(String),
    Launch(String),
    ListApps,
    StopApp(processes::App),
    StopGpuApps,
    TrimMemory,
    StartRecording,
    StopRecording,
    SaveMacro(usize, Macro),
    RemoveMacro(usize),
    PlayMacro(usize),
    SetAction(Hotkey, Action),
    /// Starts or stops writing readings to a CSV file.
    LogTo(Option<PathBuf>),
    /// Writes what this laptop supports to a text file.
    SaveReport(PathBuf),
    SetOverlay(bool),
    /// Asks for the approval the frame counter needs.
    CountFrames,
    StopAsusServices,
    StartAsusServices,
    SetRestoreOnStart(bool),
    SetSpecialKeys(bool),
    SetCloseToTray(bool),
    SetCheckUpdates(bool),
    SetAccent([u8; 3]),
    SetStartWithWindows(bool),
    Key(Hotkey),
    Quit,
}

/// Whether frames are counted for the real-time monitor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Counting {
    #[default]
    Off,
    Asking,
    Refused,
    On,
}

#[derive(Clone, Debug, Default)]
pub struct Message {
    pub number: u64,
    pub text: String,
    pub error: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Sample {
    pub cpu_load: f32,
    pub cpu_mhz: f32,
    pub cpu_temp: f32,
    pub gpu_load: f32,
    pub gpu_mhz: f32,
    pub gpu_temp: f32,
    pub gpu_watts: f32,
    pub memory: f32,
    pub battery: f32,
    /// Not in the chart or the file: many laptops do not measure it.
    pub cpu_watts: f32,
}
impl Sample {
    pub const NAMES: [(&str, &str); 9] = [
        ("CPU usage", "%"),
        ("CPU frequency", "MHz"),
        ("CPU temperature", "\u{b0}C"),
        ("GPU usage", "%"),
        ("GPU frequency", "MHz"),
        ("GPU temperature", "\u{b0}C"),
        ("GPU power", "W"),
        ("Memory", "%"),
        ("Battery", "%"),
    ];
    /// The top of the chart for each reading.
    pub const SCALE: [f32; 9] = [100.0, 6000.0, 110.0, 100.0, 3500.0, 110.0, 180.0, 100.0, 100.0];
    pub fn values(&self) -> [f32; 9] {
        [
            self.cpu_load, self.cpu_mhz, self.cpu_temp, self.gpu_load, self.gpu_mhz, self.gpu_temp, self.gpu_watts, self.memory,
            self.battery,
        ]
    }
}

#[derive(Clone, Debug, Default)]
pub struct Snapshot {
    pub ready: bool,
    pub read_only: bool,
    pub model: String,
    pub bios: String,
    pub driver_error: Option<String>,
    pub cpu: Cpu,
    pub cpu_temp: Option<u16>,
    pub cpu_watts: Option<f32>,
    pub gpu: Option<Gpu>,
    pub fans: [Option<u32>; 3],
    pub mode_supported: bool,
    /// The operating mode GMatrix set last. The firmware cannot say which mode is on:
    /// reading it only tells that the laptop has modes.
    pub mode: Option<u32>,
    pub power: PowerControls,
    pub limits: Limits,
    pub gpu_boost: bool,
    pub gpu_temp_target: bool,
    pub battery: Battery,
    pub gpu_mode: Option<GpuMode>,
    /// The graphics modes this laptop has.
    pub gpu_choices: Vec<GpuMode>,
    pub restart_pending: bool,
    pub panel: Option<Panel>,
    pub screen_brightness: Option<u8>,
    pub overdrive: Option<bool>,
    pub boot_sound: Option<bool>,
    pub fn_lock: Option<bool>,
    pub charge_limit_supported: bool,
    pub lights: Lights,
    /// Lights the laptop has besides the keyboard.
    pub other_lights: aura::Others,
    pub extras: Extras,
    /// ASUS USB and built-in devices by name.
    pub devices: Vec<(u16, String)>,
    /// The connected accessories GMatrix can control.
    pub gear: Vec<Gear>,
    pub factory: HashMap<(Mode, Fan), Curve>,
    pub rival: Option<&'static str>,
    pub running_game: Option<String>,
    pub starts_with_windows: bool,
    pub power_mode: Option<PowerMode>,
    pub cpu_boost: Option<u32>,
    pub lid_awake: bool,
    pub speaker: Option<Level>,
    pub microphone: Option<Level>,
    /// Whether quiet sound is raised on the default speaker.
    pub boost: Option<bool>,
    /// Names of the speaker and the microphone.
    pub sound_names: [Option<String>; 2],
    pub apps: Vec<processes::App>,
    pub services: Vec<(&'static str, bool)>,
    pub history: VecDeque<Sample>,
    pub recording: Option<Vec<input::Step>>,
    pub logging: Option<PathBuf>,
    pub overlay: bool,
    pub counting: Counting,
    pub config: Config,
    pub message: Message,
}

impl Snapshot {
    /// The operating mode in use, or `None` when GMatrix has not set one since the laptop started.
    pub fn active(&self) -> Option<u32> {
        self.mode.filter(|id| self.config.profile(*id).is_some())
    }
}

/// What a running game changed, so it can be put back afterwards.
struct GameSession {
    game: Game,
    mode: Option<u32>,
    hz: Option<u32>,
    visual: Visual,
    lighting: Lighting,
    lock_windows_key: bool,
}

pub struct Service {
    acpi: Option<Box<dyn Acpi>>,
    sensors: Sensors,
    snap: Snapshot,
    config_path: PathBuf,
    session: Option<GameSession>,
    was_plugged_in: Option<bool>,
    last_slow_read: Option<Instant>,
    devices: Arc<Mutex<Vec<hid::Info>>>,
    looking: Arc<AtomicBool>,
    /// Talks to mice, keyboards and headsets. Not in read-only mode.
    hub: Option<Hub>,
    gear: Arc<Mutex<Vec<Gear>>>,
    /// What the hub was told last.
    told: (Lighting, bool),
    /// The keyboard was darkened because nobody is typing.
    dark: bool,
    /// Draws the effects the keyboard cannot do alone.
    painter: Option<Painter>,
    /// GPU clock offsets in force.
    offsets: (i32, i32),
    overlay: Option<Child>,
    /// The overdrive setting to hold after a refresh rate change.
    keep_overdrive: Option<(bool, Instant)>,
    laptop: Laptop,
    firmware_light: firmware_light::Found,
    /// The profile the firmware was given last.
    applied: Option<Profile>,
    /// The latest problems, for the compatibility report.
    problems: VecDeque<String>,
    /// A problem from work on another thread.
    late: Arc<Mutex<Option<String>>>,
    /// "Optimized" has to look at the charger, asked at this time.
    gpu_due: Option<Instant>,
    was_on_usb_c: Option<bool>,
    /// The numbers shared with the program that counts frames.
    frames: Option<fps::Link>,
    counting: Arc<Mutex<Counting>>,
}

impl Service {
    pub fn new(read_only: bool, config_path: PathBuf) -> Self {
        let laptop = Laptop::here();
        let (acpi, error): (Option<Box<dyn Acpi>>, _) = match Driver::open() {
            Ok(driver) if read_only => (Some(Box::new(ReadOnly(Fitted::new(driver, laptop.clone())))), None),
            Ok(driver) => (Some(Box::new(Fitted::new(driver, laptop.clone()))), None),
            Err(e) => (None, Some(e)),
        };
        let mut service = Self::with_acpi(acpi, laptop, read_only, config_path);
        service.snap.driver_error = error;
        service
    }

    fn with_acpi(acpi: Option<Box<dyn Acpi>>, laptop: Laptop, read_only: bool, config_path: PathBuf) -> Self {
        let (config, warning) = Config::load(&config_path);
        let mut snap = Snapshot { read_only, config, model: system::model(), bios: system::bios(), ..Default::default() };
        // The laptop forgets its mode when it restarts.
        snap.mode = snap.config.active.filter(|_| snap.config.active_boot.is_some_and(|b| system::same_boot(b, system::boot_time())));
        if let Some(text) = warning {
            snap.message = Message { number: 1, text, error: true };
        }
        let mut firmware_light = Default::default();
        if let Some(acpi) = &acpi {
            for mode in Mode::ALL {
                for fan in Fan::ALL {
                    if let Some(curve) = fans::factory_curve(acpi.as_ref(), fan, mode) {
                        snap.factory.insert((mode, fan), curve);
                    }
                }
            }
            // Gaming models take curves even where the firmware does not tell all of its own.
            for fan in Fan::ALL.into_iter().filter(|_| !laptop.office()) {
                let known = Mode::ALL.into_iter().find_map(|m| snap.factory.get(&(m, fan)).copied());
                let turns = fan != Fan::Mid && fans::speed(acpi.as_ref(), fan).is_some();
                if let Some(curve) = known.or(turns.then_some(fans::TYPICAL)) {
                    Mode::ALL.into_iter().for_each(|m| _ = snap.factory.entry((m, fan)).or_insert(curve));
                }
            }
            snap.mode_supported = acpi.value(id::PERFORMANCE_MODE).is_some();
            snap.power = PowerControls::find(acpi.as_ref(), &laptop);
            snap.gpu_choices = gpu::choices(acpi.as_ref(), &laptop);
            snap.gpu_boost = acpi.value(id::GPU_BOOST).is_some();
            snap.gpu_temp_target = acpi.value(id::GPU_TEMP_TARGET).is_some();
            // Many models take a limit without listing it, so only a refusal can tell.
            snap.charge_limit_supported = true;
            firmware_light = firmware_light::find(acpi.as_ref());
        }
        snap.limits = laptop.limits();
        Self {
            acpi,
            sensors: Sensors::default(),
            snap,
            config_path,
            session: None,
            was_plugged_in: None,
            last_slow_read: None,
            devices: Arc::default(),
            looking: Arc::default(),
            hub: None,
            gear: Arc::default(),
            told: (Lighting::default(), true),
            dark: false,
            painter: None,
            offsets: (0, 0),
            overlay: None,
            keep_overdrive: None,
            laptop,
            firmware_light,
            applied: None,
            problems: VecDeque::new(),
            late: Arc::default(),
            gpu_due: None,
            was_on_usb_c: None,
            frames: None,
            counting: Arc::default(),
        }
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snap
    }

    fn acpi(&self) -> Result<&dyn Acpi> {
        self.acpi.as_deref().ok_or_else(|| "The ASUS control driver is not available on this PC.".into())
    }
    fn writable(&self) -> Result<()> {
        if self.snap.read_only { Err("Read-only mode is on, so nothing was changed.".into()) } else { Ok(()) }
    }
    fn say(&mut self, text: impl Into<String>, error: bool) {
        let text = text.into();
        if error {
            self.problems.push_back(text.clone());
            if self.problems.len() > 30 {
                self.problems.pop_front();
            }
        }
        self.snap.message = Message { number: self.snap.message.number + 1, text, error };
    }
    fn report(&mut self, result: Result<()>) {
        if let Err(e) = result {
            self.say(e, true);
        }
    }
    fn save(&self) -> Result<()> {
        self.snap.config.save(&self.config_path)
    }
    fn mode_name(&self, id: u32) -> String {
        self.snap.config.profile(id).map_or("Unknown".into(), |p| p.name.clone())
    }

    /// Reads everything the window shows.
    pub fn refresh(&mut self, visible: bool) {
        self.snap.cpu = self.sensors.cpu();
        self.snap.cpu_watts = if visible { self.sensors.cpu_watts() } else { None };
        self.snap.battery = sensors::battery();
        let mut gpu_temp = None;
        if let Some(acpi) = self.acpi.as_deref() {
            self.snap.cpu_temp = acpi.value(id::CPU_TEMP).filter(|t| (1..=120).contains(t));
            self.snap.fans = Fan::ALL.map(|f| fans::speed(acpi, f));
            self.snap.gpu_mode = gpu::current(acpi).filter(|_| !self.snap.gpu_choices.is_empty());
            gpu_temp = acpi.value(id::GPU_TEMP).filter(|t| (1..=120).contains(t));
            self.snap.overdrive = acpi.value(id::PANEL_OVERDRIVE).map(|v| v == 1);
            self.snap.boot_sound = acpi.value(id::BOOT_SOUND).map(|v| v == 1);
            // Only bit 0 is the state; bit 1 says the laptop has the feature.
            self.snap.fn_lock = acpi.value(id::FN_LOCK).map(|v| v & 1 == 1);
            if self.snap.fn_lock.is_none() && self.laptop.office() {
                self.snap.fn_lock = Some(self.snap.config.fn_lock.unwrap_or(false));
            }
        }
        self.read_extras();
        // Reading the GPU would keep it awake for nothing while nobody is looking.
        let watched = visible || self.snap.logging.is_some();
        self.snap.gpu = if watched && self.snap.gpu_mode != Some(GpuMode::Eco) {
            self.sensors.gpu(gpu_temp)
        } else {
            self.sensors.release_gpu();
            None
        };
        self.record();
        if visible {
            self.snap.speaker = audio::level(End::Speaker);
            self.snap.microphone = audio::level(End::Microphone);
            self.snap.boost = boost::state();
            self.snap.sound_names = [End::Speaker, End::Microphone].map(audio::name);
            self.snap.screen_brightness = visual::brightness();
        }
        if self.last_slow_read.is_none_or(|t| t.elapsed() > Duration::from_secs(5)) {
            self.last_slow_read = Some(Instant::now());
            self.slow_read(visible);
        }
        self.read_devices();
        self.tell_hub(visible);
        self.snap.gear = self.gear.lock().unwrap_or_else(|e| e.into_inner()).clone();
        self.snap.overlay = self.overlay.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None)));
        self.snap.counting = match &self.frames {
            Some(link) if link.running() => Counting::On,
            _ => *self.counting.lock().unwrap_or_else(|e| e.into_inner()),
        };
        self.follow_overdrive();
        self.follow_power();
        self.follow_charge();
        self.follow_light();
        self.snap.ready = true;
    }

    fn slow_read(&mut self, visible: bool) {
        self.snap.panel = display::panel();
        self.look_for_devices();
        self.snap.starts_with_windows = system::starts_with_windows();
        self.snap.power_mode = windows_power::power_mode();
        self.snap.cpu_boost = windows_power::cpu_boost();
        self.snap.lid_awake = windows_power::lid_action() == Some(0) && !self.snap.config.clamshell;
        if visible {
            self.snap.services = admin::asus_services();
        }
        let boot = system::boot_time();
        self.snap.restart_pending = self.snap.config.gpu_switch_boot.is_some_and(|b| system::same_boot(b, boot));
        self.slow_read_extras();
        self.read_processes(false);
        self.snap.rival = system::rival(&self.sensors.system);
        self.follow_games();
    }

    fn read_processes(&mut self, memory: bool) {
        let kind = ProcessRefreshKind::nothing().with_exe(UpdateKind::OnlyIfNotSet);
        let kind = if memory { kind.with_memory() } else { kind };
        self.sensors.system.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
    }

    fn list_apps(&mut self) {
        self.read_processes(true);
        self.snap.apps = processes::list(&self.sensors.system, &self.sensors.gpu_processes());
    }

    fn record(&mut self) {
        let s = &self.snap;
        let gpu = s.gpu.clone().unwrap_or_default();
        let sample = Sample {
            cpu_load: s.cpu.load,
            cpu_mhz: s.cpu.mhz as f32,
            cpu_temp: s.cpu_temp.unwrap_or(0) as f32,
            gpu_load: gpu.load as f32,
            gpu_mhz: gpu.mhz as f32,
            gpu_temp: gpu.temp as f32,
            gpu_watts: gpu.watts,
            memory: s.cpu.memory_used as f32 * 100.0 / s.cpu.memory_total.max(1) as f32,
            battery: s.battery.percent.unwrap_or(0) as f32,
            cpu_watts: s.cpu_watts.unwrap_or(0.0),
        };
        self.snap.history.push_back(sample);
        while self.snap.history.len() > HISTORY {
            self.snap.history.pop_front();
        }
        if let Some(path) = &self.snap.logging {
            let seconds = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            let line = sample.values().iter().fold(seconds.to_string(), |l, v| format!("{l},{v:.1}"));
            let written = std::fs::OpenOptions::new().append(true).open(path).and_then(|mut f| writeln!(f, "{line}"));
            if written.is_err() {
                self.snap.logging = None;
                self.say("The recording stopped because its file could not be written.", true);
            }
        }
    }

    /// Asks for ASUS devices on another thread: USB devices can take long to answer.
    fn look_for_devices(&mut self) {
        if self.looking.swap(true, Ordering::Relaxed) {
            return;
        }
        let (found, looking) = (self.devices.clone(), self.looking.clone());
        let ask = !self.snap.read_only && !cfg!(test);
        if ask && self.hub.is_none() {
            self.start_hub();
        }
        let hub = self.hub.clone();
        thread::spawn(move || {
            let devices = hid::asus_devices();
            if ask && aura::is_lit(&devices) {
                aura::ask_for_parts();
            }
            if let Some(hub) = hub {
                hub.send(Order::Devices(devices.clone()));
            }
            *found.lock().unwrap_or_else(|e| e.into_inner()) = devices;
            looking.store(false, Ordering::Relaxed);
        });
    }

    fn start_hub(&mut self) {
        let (list, late) = (self.gear.clone(), self.late.clone());
        let publish = move |gear| *list.lock().unwrap_or_else(|e| e.into_inner()) = gear;
        let complain = move |text| *late.lock().unwrap_or_else(|e| e.into_inner()) = Some(text);
        let config = &self.snap.config;
        self.told.0 = config.lighting;
        self.hub = Some(Hub::start(config.gear.clone(), config.lighting, publish, complain));
    }
    /// Synced accessories follow every change of the laptop's light.
    fn tell_hub(&mut self, visible: bool) {
        let Some(hub) = &self.hub else { return };
        if self.told.0 != self.snap.config.lighting {
            hub.send(Order::Follow(self.snap.config.lighting));
        }
        if self.told.1 != visible {
            hub.send(Order::Watched(visible));
        }
        self.told = (self.snap.config.lighting, visible);
    }
    /// Shows a change at once, saves it and passes it on.
    fn change_gear(&mut self, id: &str, order: Order) -> Result<()> {
        self.writable()?;
        let list = self.gear.clone();
        let mut list = list.lock().unwrap_or_else(|e| e.into_inner());
        let gear = list.iter_mut().find(|g| g.id == id).ok_or("That device is not connected any more.")?;
        let saved = self.snap.config.gear.entry(gear.model.clone()).or_default();
        match &order {
            Order::Set(_, what, value) => {
                if !gear.change(*what, *value) {
                    return Err(format!("{} has no such setting.", gear.name));
                }
                saved.keep(*what, *value);
            }
            Order::Light(_, zone, light) => {
                gear.relight(*zone, *light);
                saved.light = Some(*light);
            }
            Order::Sync(_, on) => saved.synced = *on,
            _ => {}
        }
        self.snap.gear = list.clone();
        drop(list);
        if let Some(hub) = &self.hub {
            hub.send(order);
        }
        self.save()
    }

    fn set_up_light(laptop: &Laptop, found: firmware_light::Found, devices: &[hid::Info]) -> aura::Setup {
        let setup = aura::Setup::find(laptop, found, devices);
        if !cfg!(test) {
            aura::use_setup(setup);
        }
        setup
    }

    fn read_devices(&mut self) {
        let devices = self.devices.lock().unwrap_or_else(|e| e.into_inner());
        let setup = Self::set_up_light(&self.laptop, self.firmware_light, &devices);
        (self.snap.lights, self.snap.other_lights) = (setup.lights, setup.others);
        let mut named: Vec<(u16, String)> = vec![];
        for d in devices.iter() {
            match named.iter_mut().find(|(p, _)| *p == d.product) {
                Some((_, name)) if name.is_empty() => *name = d.name.clone(),
                Some(_) => {}
                None => named.push((d.product, d.name.clone())),
            }
        }
        self.snap.devices = named;
    }

    /// Re-applies saved settings after a start, if the user asked for that.
    pub fn restore(&mut self) {
        if self.snap.read_only {
            return;
        }
        input::lock_windows_key(self.snap.config.lock_windows_key);
        if self.snap.rival.is_none() {
            self.follow_supply();
        }
        if self.snap.config.overlay {
            let result = self.open_overlay();
            self.report(result);
        }
        if !self.snap.config.restore_on_start {
            return;
        }
        if let Some(rival) = self.snap.rival {
            self.say(format!("Your saved settings were not applied because {rival} is running."), true);
            return;
        }
        let config = self.snap.config.clone();
        let mut problems = Vec::new();
        if let Some(mode) = config.active {
            problems.extend(self.apply_mode(mode, false).err());
        }
        if let Some(limit) = config.charge_limit.filter(|_| !config.charge_full_once) {
            problems.extend(self.acpi().and_then(|a| a.set(id::CHARGE_LIMIT, limit as u32)).err());
        }
        // The keyboard is looked for in the background, so ask directly here.
        let devices = hid::asus_devices();
        aura::ask_for_parts();
        self.snap.lights = Self::set_up_light(&self.laptop, self.firmware_light, &devices).lights;
        if self.snap.lights != Lights::None {
            problems.extend(aura::apply(&config.lighting.powered(self.snap.battery.plugged_in)).err());
        }
        problems.extend(visual::apply(config.visual).err());
        if let Some(first) = problems.into_iter().next() {
            self.say(first, true);
        }
    }

    /// Applies an operating mode. Only a click may ask for administrator approval.
    fn apply_mode(&mut self, mode: u32, asked: bool) -> Result<()> {
        let profile = self.snap.config.profile(mode).cloned().ok_or("That operating mode no longer exists.")?;
        let refused = tuning::apply(self.acpi()?, &self.laptop, self.applied.as_ref(), &profile)?;
        self.applied = Some(profile.clone());
        self.snap.mode = Some(mode);
        self.snap.config.active = Some(mode);
        self.snap.config.active_boot = Some(system::boot_time());
        let tuning = profile.tuning;
        // Tests use a stand-in for the laptop and must not change Windows either.
        if cfg!(test) {
            return refused.map_or(Ok(()), Err);
        }
        if let Some(boost) = tuning.cpu_boost {
            windows_power::set_cpu_boost(boost)?;
        }
        if self.snap.config.sync_power_mode && mode != WINDOWS {
            windows_power::set_power_mode(tuning.power_mode.unwrap_or(match profile.base {
                Mode::Silent => PowerMode::Efficiency,
                Mode::Balanced => PowerMode::Balanced,
                Mode::Turbo => PowerMode::Performance,
            }))?;
        }
        let offsets = (tuning.core_offset, tuning.memory_offset);
        if asked && offsets != self.offsets {
            admin::request(&["clocks".into(), offsets.0.to_string(), offsets.1.to_string()])?;
            self.offsets = offsets;
        }
        match refused {
            // The mode itself is on, so it is remembered all the same.
            Some(text) => self.save().and(Err(text)),
            None => Ok(()),
        }
    }

    fn follow_power(&mut self) {
        let now = self.snap.battery.plugged_in;
        let changed = self.was_plugged_in.replace(now).is_some_and(|before| before != now);
        let on_usb_c = self.snap.extras.on_usb_c;
        let other_plug = std::mem::replace(&mut self.was_on_usb_c, on_usb_c) != on_usb_c && self.snap.config.eco_on_usb_c;
        if self.snap.config.gpu_optimized && (changed || other_plug) && !self.snap.read_only {
            self.gpu_due = Some(Instant::now());
        }
        self.follow_gpu();
        if !changed || self.snap.read_only {
            return;
        }
        self.follow_supply();
        let why = if now { "plugged in" } else { "on battery" };
        let wanted = if now { self.snap.config.plugged_in } else { self.snap.config.on_battery };
        if let Some(mode) = wanted.filter(|_| self.session.is_none()) {
            match self.apply_mode(mode, false) {
                Ok(()) => self.say(format!("{} mode is on because the laptop is {why}.", self.mode_name(mode)), false),
                Err(e) => self.say(e, true),
            }
        }
        if self.snap.config.panel_saver {
            let result = self.auto_refresh_rate();
            self.report(result);
        }
    }

    /// Changing the refresh rate can turn panel overdrive off a moment later, so it is watched for a while.
    fn change_rate(&mut self, hz: u32) -> Result<()> {
        self.writable()?;
        let wanted = self.keep_overdrive.map(|(on, _)| on).or(self.snap.overdrive);
        display::set_refresh_rate(hz)?;
        self.keep_overdrive = wanted.map(|on| (on, Instant::now()));
        Ok(())
    }

    fn follow_overdrive(&mut self) {
        let Some((wanted, since)) = self.keep_overdrive else { return };
        if self.snap.overdrive != Some(wanted) && self.acpi().and_then(|a| a.set(id::PANEL_OVERDRIVE, wanted as u32)).is_ok() {
            self.snap.overdrive = Some(wanted);
        }
        if since.elapsed() > Duration::from_secs(10) {
            self.keep_overdrive = None;
        }
    }

    fn auto_refresh_rate(&mut self) -> Result<()> {
        let Some(panel) = display::panel() else { return Ok(()) };
        let wanted = if self.snap.battery.plugged_in {
            panel.rates.last()
        } else {
            panel.rates.iter().find(|r| **r >= 59)
        };
        match wanted.copied().filter(|hz| *hz != panel.hz) {
            Some(hz) => self.change_rate(hz),
            None => Ok(()),
        }
    }

    /// "Optimized": dedicated GPU off on battery, on when plugged in. Never touches Ultimate.
    fn auto_gpu(&mut self) -> Result<()> {
        let target = if self.wants_gpu() { GpuMode::Standard } else { GpuMode::Eco };
        let current = gpu::current(self.acpi()?);
        if current == Some(target) || !matches!(current, Some(GpuMode::Eco | GpuMode::Standard)) {
            return Ok(());
        }
        self.switch_gpu(target).map(|_| ())
    }

    fn switch_gpu(&mut self, target: GpuMode) -> Result<String> {
        self.writable()?;
        if !self.snap.gpu_choices.contains(&target) {
            return Err(format!("This laptop does not have the {} graphics mode.", target.name()));
        }
        let now = Situation {
            mode: gpu::current(self.acpi()?).ok_or("This laptop does not support switching graphics modes.")?,
            restart_pending: self.snap.restart_pending,
            panel_on_dedicated: display::panel_on_dedicated(),
        };
        let step = gpu::plan(&now, target)?;
        self.writable()?;
        if step == Step::SetEco(true) {
            self.clear_gpu();
            self.sensors.release_gpu();
            self.snap.gpu = None;
        }
        gpu::run(self.acpi()?, step)?;
        if let Step::SetEco(on) = step {
            // The driver needs a moment to come back.
            self.follow_nvidia(on, Duration::from_secs(if on { 0 } else { 5 }));
        }
        if matches!(step, Step::SetMux { .. }) {
            self.snap.config.gpu_switch_boot = Some(system::boot_time());
            self.snap.restart_pending = true;
            self.save()?;
            return Ok(format!("{} is set. Restart the laptop to finish.", target.name()));
        }
        Ok(format!("{} graphics mode is on.", target.name()))
    }

    /// Ends a one-time full charge once the battery is full.
    fn follow_charge(&mut self) {
        if self.snap.config.charge_full_once && self.snap.battery.percent == Some(100) && !self.snap.read_only {
            let result = self.run(Command::SetChargeFullOnce(false)).map(|_| ());
            self.report(result);
        }
    }

    /// Darkens an unused keyboard and keeps live effects current.
    fn follow_light(&mut self) {
        if self.snap.lights == Lights::None || self.snap.read_only || self.snap.rival.is_some() {
            return;
        }
        let c = &self.snap.config;
        let timeout = c.light_timeouts[!self.snap.battery.plugged_in as usize];
        let unused = timeout > 0 && input::idle_seconds() >= timeout;
        if unused != self.dark {
            let level = if unused { 0 } else { c.lighting.brightness };
            if aura::set_brightness(level).is_ok() {
                self.dark = unused;
            }
        }
        let effect = self.snap.config.lighting.effect;
        if !effect.is_live() || !self.snap.lights.effects().contains(&effect) {
            self.painter = None;
            return;
        }
        let scene = self.scene();
        match &self.painter {
            Some(painter) => {
                painter.update(scene);
                if let Some(e) = painter.take_error() {
                    self.say(e, true);
                }
            }
            None => self.painter = Some(Painter::start(scene)),
        }
    }

    fn scene(&self) -> Scene {
        let mut light = self.snap.config.lighting.powered(self.snap.battery.plugged_in);
        if self.dark || light.brightness == 0 {
            (light.effect, light.colors) = (Effect::Zones, [[0; 3]; 4]);
        }
        Scene {
            light,
            cpu_temp: self.snap.cpu_temp.unwrap_or(45),
            battery: self.snap.battery.percent.unwrap_or(100),
            gpu: self.snap.gpu_mode,
        }
    }

    /// Gives the keyboard and the screen back when GMatrix closes.
    fn finish(&mut self) {
        self.close_overlay();
        if self.snap.config.clamshell && !self.snap.read_only {
            let _ = self.give_lid_back();
        }
        if self.painter.take().is_some() {
            let _ = lamps::release();
        }
    }

    /// Something should happen soon after the next key press or on the next frame.
    fn is_restless(&self) -> bool {
        self.dark
    }

    fn follow_games(&mut self) {
        let running = self
            .snap
            .config
            .games
            .iter()
            .filter(|g| g.has_profile())
            .find(|g| {
                let mut processes = self.sensors.system.processes().values();
                processes.any(|p| p.exe().is_some_and(|exe| library::is_inside(exe, &g.path)))
            })
            .cloned();
        self.game_changed(running);
    }

    fn game_changed(&mut self, running: Option<Game>) {
        if self.session.as_ref().map(|s| &s.game.launch) == running.as_ref().map(|g| &g.launch) {
            return;
        }
        if let Some(old) = self.session.take() {
            self.end_session(old);
        }
        self.snap.running_game = running.as_ref().map(|g| g.name.clone());
        let Some(game) = running else { return };
        self.session = Some(GameSession {
            // Performance is what the laptop starts in.
            mode: self.snap.active().or(Some(tuning::PERFORMANCE)),
            hz: self.snap.panel.as_ref().map(|p| p.hz),
            visual: self.snap.config.visual,
            lighting: self.snap.config.lighting,
            lock_windows_key: self.snap.config.lock_windows_key,
            game: game.clone(),
        });
        let mut results = vec![];
        if let Some(mode) = game.mode {
            results.push(self.apply_mode(mode, false));
        }
        if let Some(hz) = game.hz {
            results.push(self.change_rate(hz));
        }
        if let Some(v) = game.visual {
            results.push(self.set_visual(v));
        }
        if let Some(effect) = game.effect {
            results.push(self.set_lighting(Lighting { effect, ..self.snap.config.lighting }));
        }
        if game.lock_windows_key && self.writable().is_ok() {
            input::lock_windows_key(true);
        }
        match results.into_iter().find_map(|r| r.err()) {
            Some(e) => self.say(e, true),
            None => self.say(format!("{} is running. Its profile is on.", game.name), false),
        }
    }

    /// Puts back what a game changed, but only what the user has not changed since.
    fn end_session(&mut self, old: GameSession) {
        let mut results = vec![];
        if old.game.mode.is_some() && self.snap.active() == old.game.mode {
            if let Some(mode) = old.mode {
                results.push(self.apply_mode(mode, false));
            }
        }
        if let (Some(hz), Some(before)) = (old.game.hz, old.hz) {
            let unchanged = self.snap.panel.as_ref().is_some_and(|p| p.hz == hz);
            if hz != before && unchanged && self.writable().is_ok() {
                results.push(self.change_rate(before));
            }
        }
        if old.game.visual == Some(self.snap.config.visual) {
            results.push(self.set_visual(old.visual));
        }
        if old.game.effect == Some(self.snap.config.lighting.effect) {
            results.push(self.set_lighting(old.lighting));
        }
        if old.game.lock_windows_key {
            input::lock_windows_key(old.lock_windows_key);
        }
        results.into_iter().for_each(|r| self.report(r));
    }

    fn set_visual(&mut self, v: Visual) -> Result<()> {
        self.writable()?;
        visual::apply(v)?;
        self.snap.config.visual = v;
        Ok(())
    }

    fn set_lighting(&mut self, light: Lighting) -> Result<()> {
        self.writable()?;
        if !light.effect.is_live() {
            // Stop drawing first, or the two would fight over the keyboard.
            self.painter = None;
        }
        aura::apply(&light.powered(self.snap.battery.plugged_in))?;
        self.snap.config.lighting = light;
        self.dark = false;
        self.follow_light();
        Ok(())
    }

    pub fn handle(&mut self, command: Command) {
        match self.run(command) {
            Ok(Some(text)) => self.say(text, false),
            Ok(None) => {}
            Err(e) => self.say(e, true),
        }
        self.tell_hub(self.told.1);
    }

    fn run(&mut self, command: Command) -> Result<Option<String>> {
        let done = |text: String| Ok(Some(text));
        let on_off = |on: bool| if on { "on" } else { "off" };
        match command {
            Command::SetMode(mode) => {
                self.writable()?;
                self.apply_mode(mode, true)?;
                self.save()?;
                done(format!("{} mode is on.", self.mode_name(mode)))
            }
            Command::SaveProfile(mut profile) => {
                self.writable()?;
                profile.tuning = profile.tuning.made_safe(&self.snap.limits);
                for fan in Fan::ALL {
                    let floor = self.snap.factory.get(&(Mode::Silent, fan)).copied();
                    let curve = &mut profile.tuning.curves[fan as usize];
                    *curve = curve.map(|c| c.made_safe(floor));
                }
                let (id, name) = (profile.id, profile.name.clone());
                let active = self.snap.active() == Some(id);
                let slot = self.snap.config.profiles.iter_mut().find(|p| p.id == id);
                *slot.ok_or("That operating mode no longer exists.")? = profile;
                self.save()?;
                if active {
                    self.apply_mode(id, true)?;
                    return done(format!("{name} was saved and is in use."));
                }
                done(format!("{name} was saved."))
            }
            Command::AddManual => {
                let id = self.snap.config.add_manual();
                self.save()?;
                done(format!("{} was added.", self.mode_name(id)))
            }
            Command::RemoveManual(id) => {
                let name = self.mode_name(id);
                let config = &mut self.snap.config;
                if id < tuning::FIRST_MANUAL || config.manuals().count() < 2 {
                    return Err("One manual mode has to stay.".into());
                }
                if config.active == Some(id) {
                    return Err("Switch to another operating mode first.".into());
                }
                config.profiles.retain(|p| p.id != id);
                let forget = |m: &mut Option<u32>| *m = m.filter(|m| *m != id);
                forget(&mut config.plugged_in);
                forget(&mut config.on_battery);
                config.games.iter_mut().for_each(|g| forget(&mut g.mode));
                self.save()?;
                done(format!("{name} was removed."))
            }
            Command::SetAutoModes { plugged_in, on_battery } => {
                self.snap.config.plugged_in = plugged_in;
                self.snap.config.on_battery = on_battery;
                self.save().map(|_| None)
            }
            Command::SetSyncPowerMode(on) => {
                self.snap.config.sync_power_mode = on;
                self.save().map(|_| None)
            }
            Command::SetGpu(target) => {
                let text = self.switch_gpu(target)?;
                self.snap.config.gpu_optimized = false;
                self.save()?;
                done(text)
            }
            Command::SetGpuOptimized(on) => {
                self.writable()?;
                if on && self.snap.gpu_mode == Some(GpuMode::Ultimate) {
                    return Err("Switch to Standard and restart first. The screen is running on the dedicated GPU.".into());
                }
                self.snap.config.gpu_optimized = on;
                self.save()?;
                if on {
                    self.auto_gpu()?;
                }
                done(format!("Optimized graphics is {}.", on_off(on)))
            }
            Command::Restart => {
                self.writable()?;
                system::restart()?;
                done("Restarting in 5 seconds.".into())
            }
            Command::SetRefreshRate(hz) => {
                self.writable()?;
                self.change_rate(hz)?;
                self.snap.panel = display::panel();
                done(format!("The screen is at {hz} Hz."))
            }
            Command::SetPanelSaver(on) => {
                self.writable()?;
                self.snap.config.panel_saver = on;
                self.save()?;
                if on { self.auto_refresh_rate().map(|_| None) } else { Ok(None) }
            }
            Command::SetOverdrive(on) => {
                self.acpi()?.set(id::PANEL_OVERDRIVE, on as u32)?;
                self.snap.overdrive = Some(on);
                self.keep_overdrive = None;
                done(format!("Panel overdrive is {}.", on_off(on)))
            }
            Command::SetVisual(v) => {
                self.set_visual(v)?;
                self.save().map(|_| None)
            }
            Command::SetScreenBrightness(percent) => {
                self.writable()?;
                visual::set_brightness(percent)?;
                self.snap.screen_brightness = Some(percent);
                Ok(None)
            }
            Command::SetBootSound(on) => {
                self.acpi()?.set(id::BOOT_SOUND, on as u32)?;
                self.snap.boot_sound = Some(on);
                done(format!("The start-up sound is {}.", on_off(on)))
            }
            Command::SetFnLock(on) => {
                self.writable()?;
                let firmware = self.acpi()?.set(id::FN_LOCK, on as u32);
                if self.laptop.office() {
                    aura::set_fn_lock(on).or(firmware)?;
                } else {
                    firmware?;
                }
                self.snap.fn_lock = Some(on);
                self.snap.config.fn_lock = Some(on);
                self.save()?;
                done(if on { "F1-F12 work without holding Fn.".into() } else { "Hold Fn to use F1-F12.".into() })
            }
            Command::SetWindowsKeyLock(on) => {
                self.writable()?;
                input::lock_windows_key(on);
                self.snap.config.lock_windows_key = on;
                self.save()?;
                done(format!("The Windows key is {}.", on_off(!on)))
            }
            Command::ToggleTouchpad => {
                self.writable()?;
                input::toggle_touchpad();
                Ok(None)
            }
            Command::SetChargeLimit(limit) => {
                let wanted = limit;
                let limit = self.laptop.charge_limit(wanted);
                self.acpi()?.set(id::CHARGE_LIMIT, limit as u32)?;
                self.snap.config.charge_limit = Some(limit);
                self.snap.config.charge_full_once = false;
                self.save()?;
                done(if limit == wanted {
                    format!("The battery will stop charging at {limit}%.")
                } else {
                    format!("The battery will stop charging at {limit}%, the nearest limit this model takes.")
                })
            }
            Command::SetChargeFullOnce(on) => {
                let limit = if on { 100 } else { self.snap.config.charge_limit.unwrap_or(100) };
                self.acpi()?.set(id::CHARGE_LIMIT, limit as u32)?;
                self.snap.config.charge_full_once = on;
                self.save()?;
                done(if on { "The battery will charge to 100% once.".into() } else { format!("The charge limit is {limit}% again.") })
            }
            Command::BatteryReport => {
                windows_power::battery_report()?;
                Ok(None)
            }
            Command::SetLidAwake(on) => {
                self.writable()?;
                let now = windows_power::lid_action().unwrap_or(1);
                self.snap.config.clamshell = false;
                if on {
                    if now != 0 {
                        self.snap.config.lid_before = Some(now);
                    }
                    windows_power::set_lid_action(0)?;
                } else {
                    windows_power::set_lid_action(self.snap.config.lid_before.take().unwrap_or(1))?;
                }
                self.snap.lid_awake = on;
                self.save().map(|_| None)
            }
            Command::SetLighting(light) => {
                self.set_lighting(light)?;
                self.save().map(|_| None)
            }
            Command::SetGear(id, what, value) => self.change_gear(&id.clone(), Order::Set(id, what, value)).map(|_| None),
            Command::SetGearLight(id, zone, light) => self.change_gear(&id.clone(), Order::Light(id, zone, light)).map(|_| None),
            Command::SyncGear(id, on) => self.change_gear(&id.clone(), Order::Sync(id, on)).map(|_| None),
            Command::SetExtra(extra) => self.set_extra(extra),
            Command::SetLightTimeouts(seconds) => {
                self.snap.config.light_timeouts = seconds;
                self.save().map(|_| None)
            }
            Command::SetVolume(end, level) => {
                self.writable()?;
                audio::set(end, level)?;
                *(if end == End::Speaker { &mut self.snap.speaker } else { &mut self.snap.microphone }) = Some(level);
                Ok(None)
            }
            Command::SetBoost(on) => {
                self.writable()?;
                boost::set(on)?;
                self.snap.boost = boost::state();
                if self.snap.boost != Some(on) {
                    return Err("This speaker did not take the sound boost setting.".into());
                }
                done(if on { "Sound boost is on for this speaker. Restart the music or video if you hear no change.".into() } else { "Sound boost is off.".into() })
            }
            Command::ScanGames => {
                let new = library::merge(&mut self.snap.config.games, library::scan());
                self.save()?;
                done(match new {
                    0 => "No new games were found.".into(),
                    1 => "1 game was added.".into(),
                    n => format!("{n} games were added."),
                })
            }
            Command::AddGame(game) => {
                let name = game.name.clone();
                if library::merge(&mut self.snap.config.games, vec![game]) == 0 {
                    return Err(format!("{name} is already in your library."));
                }
                self.save()?;
                done(format!("{name} was added."))
            }
            Command::UpdateGame(game) => {
                if let Some(slot) = self.snap.config.games.iter_mut().find(|g| g.launch == game.launch) {
                    *slot = game;
                }
                self.save().map(|_| None)
            }
            Command::RemoveGame(launch) => {
                self.snap.config.games.retain(|g| g.launch != launch);
                self.save()?;
                done("Removed from the library. It is still installed.".into())
            }
            Command::Launch(launch) => {
                let game = self.snap.config.games.iter().find(|g| g.launch == launch);
                let game = game.ok_or("That game is no longer in the library.")?;
                library::launch(game)?;
                done(format!("Starting {}.", game.name))
            }
            Command::ListApps => {
                self.list_apps();
                Ok(None)
            }
            Command::StopApp(app) => {
                self.writable()?;
                processes::stop(&self.sensors.system, &app)?;
                self.snap.apps.retain(|a| a.name != app.name);
                done(format!("{} was stopped.", app.name))
            }
            Command::StopGpuApps => {
                self.writable()?;
                let apps: Vec<_> = self.snap.apps.iter().filter(|a| a.on_gpu).cloned().collect();
                let stopped = apps.iter().filter(|a| processes::stop(&self.sensors.system, a).is_ok()).count();
                self.list_apps();
                done(format!("{stopped} of {} apps were stopped.", apps.len()))
            }
            Command::TrimMemory => {
                self.writable()?;
                let before = self.sensors.cpu().memory_used;
                self.read_processes(false);
                processes::trim(&self.sensors.system);
                self.snap.cpu = self.sensors.cpu();
                let freed = before.saturating_sub(self.snap.cpu.memory_used) as f64 / (1 << 30) as f64;
                self.list_apps();
                done(format!("{freed:.1} GB of memory was freed. No app was closed."))
            }
            Command::StartRecording => {
                self.writable()?;
                input::start_recording();
                Ok(None)
            }
            Command::StopRecording => {
                let steps = input::stop_recording();
                if steps.is_empty() {
                    return Err("Nothing was recorded.".into());
                }
                let macros = &mut self.snap.config.macros;
                let name = (1..).map(|n| format!("Macro {n}")).find(|n| macros.iter().all(|m| m.name != *n)).unwrap();
                macros.push(Macro { name: name.clone(), steps });
                self.save()?;
                done(format!("{name} was saved."))
            }
            Command::SaveMacro(i, edited) => {
                let config = &mut self.snap.config;
                let clash = config.macros.iter().enumerate().any(|(n, m)| n != i && m.name == edited.name);
                if clash || edited.name.trim().is_empty() {
                    return Err("Give the macro a name no other macro has.".into());
                }
                let Some(slot) = config.macros.get_mut(i) else { return Ok(None) };
                let old = std::mem::replace(slot, edited.clone()).name;
                for (_, action) in &mut config.keys {
                    if *action == Action::Macro(old.clone()) {
                        *action = Action::Macro(edited.name.clone());
                    }
                }
                self.save().map(|_| None)
            }
            Command::RemoveMacro(i) => {
                if i < self.snap.config.macros.len() {
                    let gone = self.snap.config.macros.remove(i);
                    self.snap.config.keys.retain(|(_, a)| *a != Action::Macro(gone.name.clone()));
                    self.save()?;
                }
                Ok(None)
            }
            Command::PlayMacro(i) => {
                self.writable()?;
                let steps = self.snap.config.macros.get(i).ok_or("That macro no longer exists.")?.steps.clone();
                input::play(steps).map(|_| None)
            }
            Command::SetAction(key, action) => {
                self.snap.config.set_action(key, action);
                self.save().map(|_| None)
            }
            Command::LogTo(path) => {
                if let Some(path) = &path {
                    let header = Sample::NAMES.iter().fold("Unix time".into(), |l: String, (n, u)| format!("{l},{n} ({u})"));
                    std::fs::write(path, format!("\u{feff}{header}\n")).map_err(|e| format!("The file could not be created: {e}"))?;
                }
                self.snap.logging = path;
                Ok(None)
            }
            Command::SaveReport(path) => {
                std::fs::write(&path, self.report_text()).map_err(|e| format!("The file could not be created: {e}"))?;
                done(format!("The report was saved as {}.", path.display()))
            }
            Command::SetOverlay(on) => {
                self.close_overlay();
                if on {
                    self.open_overlay()?;
                    let unasked = *self.counting.lock().unwrap_or_else(|e| e.into_inner()) == Counting::Off;
                    if unasked && !self.snap.read_only && overlay::Settings::load(&overlay::Settings::path()).blocks.fps {
                        self.count_frames();
                    }
                }
                self.snap.config.overlay = on;
                if self.snap.read_only { Ok(None) } else { self.save().map(|_| None) }
            }
            Command::CountFrames => {
                self.writable()?;
                self.count_frames();
                Ok(None)
            }
            Command::StopAsusServices => {
                self.writable()?;
                let running: Vec<String> = self.snap.services.iter().filter(|(_, on)| *on).map(|(n, _)| n.to_string()).collect();
                if running.is_empty() {
                    return Err("No ASUS services are running.".into());
                }
                let args: Vec<String> = std::iter::once("stop-services".into()).chain(running.iter().cloned()).collect();
                let result = admin::request(&args);
                self.snap.services = admin::asus_services();
                result?;
                self.snap.config.stopped_services = running;
                self.save()?;
                done("ASUS services were stopped.".into())
            }
            Command::StartAsusServices => {
                self.writable()?;
                let names = self.snap.config.stopped_services.clone();
                if names.is_empty() {
                    return Err("GMatrix has not stopped any ASUS services.".into());
                }
                let args: Vec<String> = std::iter::once("start-services".into()).chain(names).collect();
                let result = admin::request(&args);
                self.snap.services = admin::asus_services();
                result?;
                self.snap.config.stopped_services.clear();
                self.save()?;
                done("ASUS services were started again.".into())
            }
            Command::SetRestoreOnStart(on) => {
                self.snap.config.restore_on_start = on;
                self.save().map(|_| None)
            }
            Command::SetSpecialKeys(on) => {
                self.snap.config.special_keys = on;
                self.save().map(|_| None)
            }
            Command::SetCloseToTray(on) => {
                self.snap.config.close_to_tray = on;
                self.save().map(|_| None)
            }
            Command::SetCheckUpdates(on) => {
                self.snap.config.check_updates = on;
                self.save().map(|_| None)
            }
            Command::SetAccent(color) => {
                self.snap.config.accent = color;
                self.save().map(|_| None)
            }
            Command::SetStartWithWindows(on) => {
                self.writable()?;
                system::set_start_with_windows(on)?;
                self.snap.starts_with_windows = on;
                Ok(None)
            }
            Command::Key(key) => self.key(key),
            Command::Quit => {
                self.close_overlay();
                Ok(None)
            }
        }
    }

    /// What this laptop supports and how GMatrix treats it. No serial number, user name or files.
    pub fn report_text(&self) -> String {
        let (s, l) = (&self.snap, &self.laptop);
        let mut out = format!("GMatrix {} compatibility report\r\n\r\n", env!("CARGO_PKG_VERSION"));
        let mut line = |name: &str, value: String| out += &format!("{name}: {value}\r\n");
        line("Model", s.model.clone());
        line("Family", l.family().into());
        line("BIOS", s.bios.clone());
        line("Processor", s.cpu.name.clone());
        line("Graphics", system::graphics_adapters().join(", "));
        line("ASUS driver", s.driver_error.clone().unwrap_or("found".into()));
        line("Other control app", s.rival.unwrap_or("none").into());
        line("ASUS services running", s.services.iter().filter(|(_, on)| *on).map(|(n, _)| *n).collect::<Vec<_>>().join(", "));
        line("Windows key events", events::check().err().unwrap_or("found".into()));
        line("Operating modes", s.mode_supported.to_string());
        line("Graphics modes", format!("{:?}, now {:?}", s.gpu_choices, s.gpu_mode));
        line("Fans", format!("{:?}", s.fans));
        line("Factory curves", s.factory.len().to_string());
        line("Power limits", format!("{:?} {:?}", s.power, s.limits));
        line("GPU boost, GPU target", format!("{}, {}", s.gpu_boost, s.gpu_temp_target));
        line("Keyboard light", format!("{:?}, firmware {:?}", s.lights, self.firmware_light));
        line("Other lights, charger", format!("{:?}, USB-C {:?}", s.other_lights, s.extras.on_usb_c));
        line("Graphics memory", s.extras.graphics_memory.as_ref().map_or("fixed".into(), |m| m.choices.iter().map(|c| c.name()).collect::<Vec<_>>().join(", ")));
        line("Screen", s.panel.as_ref().map_or("off".into(), |p| format!("{} x {}, {:?} Hz, on {}", p.width, p.height, p.rates, p.adapter)));
        out += "\r\nFirmware controls\r\n";
        match Driver::open() {
            Ok(driver) => {
                for (name, device) in id::ALL {
                    // Fan curves have one answer per mode, and use all of its bytes.
                    let curve = [id::CPU_CURVE, id::GPU_CURVE, id::MID_CURVE].contains(&device);
                    let answers: Vec<String> = (0..if curve { 3 } else { 1 })
                        .map(|arg| driver.read(device, arg).map_or("-".into(), |raw| {
                            raw[..if curve { 16 } else { 4 }].iter().map(|b| format!("{b:02X}")).collect::<String>()
                        }))
                        .collect();
                    out += &format!("{device:08X} {name}: {}\r\n", answers.join(" "));
                }
            }
            Err(e) => out += &format!("{e}\r\n"),
        }
        out += "\r\nASUS USB and built-in devices\r\n";
        for d in hid::asus_devices() {
            out += &format!(
                "{:04X} {} usage {:04X}/{:02X} in {} out {} feature {} reports {:02X?}\r\n",
                d.product, d.name, d.usage_page, d.usage, d.input_len, d.output_len, d.feature_len, d.reports
            );
        }
        if !s.read_only {
            let answer = aura::describe().map_or_else(|e| e, |a| a.iter().take(24).map(|b| format!("{b:02X} ")).collect());
            out += &format!("Keyboard answer: {answer}\r\n");
        }
        out += "\r\nMice, keyboards and headsets GMatrix can control\r\n";
        for g in &s.gear {
            let settings = g.settings.iter().map(|s| format!("{:?} {}", s.what, s.value)).collect::<Vec<_>>().join(", ");
            out += &format!("{} ({}): answers {}, {:?}, light {:?}, {settings}\r\n", g.name, g.model, g.ready, g.charge, g.lights);
        }
        if s.gear.is_empty() {
            out += "none\r\n";
        }
        out += "\r\nLatest problems\r\n";
        out += &if self.problems.is_empty() { "none".into() } else { self.problems.iter().cloned().collect::<Vec<_>>().join("\r\n") };
        out + "\r\n"
    }

    fn open_overlay(&mut self) -> Result<()> {
        if self.frames.is_none() {
            self.frames = fps::Link::create();
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let owner = format!("--fps={}", std::process::id());
        let child = std::process::Command::new(exe).args(["--overlay", &owner]).creation_flags(0x0800_0000).spawn();
        self.overlay = Some(child.map_err(|e| format!("The monitor could not start: {e}"))?);
        self.snap.overlay = true;
        Ok(())
    }

    /// Starts the frame counter once. Windows asks the user first, so this does not wait here.
    fn count_frames(&mut self) {
        let Some(link) = self.frames.or_else(fps::Link::create) else { return };
        self.frames = Some(link);
        let state = self.counting.clone();
        let set = move |to| *state.lock().unwrap_or_else(|e| e.into_inner()) = to;
        if link.running() || self.snap.counting == Counting::Asking {
            return;
        }
        set(Counting::Asking);
        self.snap.counting = Counting::Asking;
        let late = self.late.clone();
        thread::spawn(move || {
            if admin::count_frames().is_err() {
                return set(Counting::Refused);
            }
            let started = (0..50).any(|_| {
                thread::sleep(Duration::from_millis(100));
                link.running()
            });
            if !started {
                *late.lock().unwrap_or_else(|e| e.into_inner()) = Some("Windows did not let GMatrix count frames, so the monitor shows no frame rate.".into());
            }
            set(if started { Counting::On } else { Counting::Refused });
        });
    }

    fn close_overlay(&mut self) {
        if let Some(mut child) = self.overlay.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(link) = &self.frames {
            link.watch(0);
        }
        self.snap.overlay = false;
    }

    fn key(&mut self, key: Hotkey) -> Result<Option<String>> {
        self.writable()?;
        match key {
            Hotkey::BrightnessUp | Hotkey::BrightnessDown => {
                let level = self.snap.config.lighting.brightness;
                let level = if key == Hotkey::BrightnessUp { (level + 1).min(3) } else { level.saturating_sub(1) };
                aura::set_brightness(level)?;
                self.snap.config.lighting.brightness = level;
                self.save().map(|_| None)
            }
            Hotkey::NextBrightness => {
                let level = (self.snap.config.lighting.brightness + 1) % 4;
                aura::set_brightness(level)?;
                self.snap.config.lighting.brightness = level;
                self.save().map(|_| None)
            }
            // ASUS's own service handles these when it runs.
            Hotkey::Touchpad | Hotkey::Sleep | Hotkey::ScreenDimmer | Hotkey::ScreenBrighter | Hotkey::ScreenOff | Hotkey::FnLock | Hotkey::WindowsKey
                if self.snap.services.contains(&("ASUSOptimization", true)) =>
            {
                Ok(None)
            }
            Hotkey::Touchpad => self.run(Command::ToggleTouchpad),
            Hotkey::ScreenOff => {
                input::screen_off();
                Ok(None)
            }
            Hotkey::FnLock => self.run(Command::SetFnLock(!self.snap.fn_lock.unwrap_or(false))),
            Hotkey::WindowsKey => self.run(Command::SetWindowsKeyLock(!self.snap.config.lock_windows_key)),
            Hotkey::Sleep if self.laptop.own_sleep_key() => Ok(None),
            Hotkey::ScreenDimmer | Hotkey::ScreenBrighter if self.laptop.own_brightness_keys() => Ok(None),
            Hotkey::Sleep => {
                input::press(&[0x5F]);
                Ok(None)
            }
            Hotkey::ScreenDimmer | Hotkey::ScreenBrighter => {
                let now = visual::brightness().unwrap_or(50);
                if self.laptop.tuf() {
                    // Windows may already be changing it on these models.
                    thread::sleep(Duration::from_millis(100));
                    if visual::brightness().is_some_and(|b| b != now) {
                        return Ok(None);
                    }
                }
                let next = if key == Hotkey::ScreenBrighter { now.saturating_add(10).min(100) } else { now.saturating_sub(10) };
                self.run(Command::SetScreenBrightness(next))
            }
            key => {
                let action = self.snap.config.action(key);
                self.act(action)
            }
        }
    }

    fn act(&mut self, action: Action) -> Result<Option<String>> {
        match action {
            Action::Nothing | Action::OpenApp => return Ok(None),
            Action::NextMode => {
                let ids: Vec<u32> = self.snap.config.profiles.iter().map(|p| p.id).filter(|id| *id != WINDOWS).collect();
                let at = self.snap.active().and_then(|a| ids.iter().position(|id| *id == a));
                return self.run(Command::SetMode(ids[at.map_or(1, |i| (i + 1) % ids.len())]));
            }
            Action::NextEffect => {
                let mut light = self.snap.config.lighting;
                let effects = self.snap.lights.effects();
                let at = effects.iter().position(|e| *e == light.effect).unwrap_or(0);
                light.effect = *effects.get((at + 1) % effects.len().max(1)).ok_or("This keyboard has no lighting effects.")?;
                return self.run(Command::SetLighting(light));
            }
            Action::NextVisual => {
                let at = Visual::ALL.iter().position(|v| *v == self.snap.config.visual).unwrap_or(0);
                let next = Visual::ALL[(at + 1) % Visual::ALL.len()];
                self.run(Command::SetVisual(next))?;
                return Ok(Some(format!("GameVisual: {}", next.name())));
            }
            Action::MuteMicrophone => {
                let level = audio::level(End::Microphone).ok_or("No microphone was found.")?;
                self.run(Command::SetVolume(End::Microphone, Level { muted: !level.muted, ..level }))?;
                return Ok(Some(format!("The microphone is {}.", if level.muted { "on" } else { "muted" })));
            }
            Action::MuteSound => input::press(&[0xAD]),
            Action::PlayPause => input::press(&[0xB3]),
            Action::Screenshot => input::press(&[0x5B, 0xA0, b'S' as u16]),
            Action::ScreenOff => input::screen_off(),
            Action::LockPc => input::lock_pc(),
            Action::Touchpad => input::toggle_touchpad(),
            Action::WindowsKeyLock => return self.run(Command::SetWindowsKeyLock(!self.snap.config.lock_windows_key)),
            Action::MaxRefreshRate => {
                let panel = display::panel().ok_or("The built-in screen is off.")?;
                let max = panel.rates.last().copied().unwrap_or(panel.hz);
                let low = panel.rates.iter().copied().find(|r| *r >= 59).unwrap_or(max);
                return self.run(Command::SetRefreshRate(if panel.hz == max { low } else { max }));
            }
            Action::Overlay => return self.run(Command::SetOverlay(!self.snap.overlay)),
            Action::Calculator => library::start(std::path::Path::new("calc.exe"))?,
            Action::Program(path) => library::start(&path)?,
            Action::Macro(name) => {
                let i = self.snap.config.macros.iter().position(|m| m.name == name).ok_or("That macro no longer exists.")?;
                return self.run(Command::PlayMacro(i));
            }
        }
        Ok(None)
    }
}

/// The window's connection to the service thread.
#[derive(Clone)]
pub struct Handle {
    commands: Sender<Command>,
    shared: Arc<Mutex<Snapshot>>,
    visible: Arc<AtomicBool>,
    open_requested: Arc<AtomicBool>,
}

impl Handle {
    /// A handle without a service or a laptop behind it, for testing the window.
    #[doc(hidden)]
    pub fn detached(snapshot: Snapshot) -> (Self, Receiver<Command>) {
        let (commands, inbox) = channel();
        let shared = Arc::new(Mutex::new(snapshot));
        (Self { commands, shared, visible: Arc::default(), open_requested: Arc::default() }, inbox)
    }
    #[doc(hidden)]
    pub fn edit(&self, change: impl FnOnce(&mut Snapshot)) {
        change(&mut self.shared.lock().unwrap_or_else(|e| e.into_inner()));
    }
    pub fn send(&self, command: Command) {
        let _ = self.commands.send(command);
    }
    pub fn snapshot(&self) -> Snapshot {
        self.shared.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
    pub fn set_visible(&self, visible: bool) {
        self.visible.store(visible, Ordering::Relaxed);
    }
    pub fn request_open(&self) {
        self.open_requested.store(true, Ordering::Relaxed);
    }
    pub fn take_open_request(&self) -> bool {
        self.open_requested.swap(false, Ordering::Relaxed)
    }
}

pub fn start(read_only: bool, on_change: impl Fn() + Send + Sync + 'static) -> Handle {
    let (commands, inbox) = channel();
    let handle = Handle {
        commands,
        shared: Arc::default(),
        visible: Arc::new(AtomicBool::new(true)),
        open_requested: Arc::default(),
    };
    let link = handle.clone();
    if !read_only {
        let link = handle.clone();
        overlay::on_hotkey(move || link.send(Command::SetOverlay(!link.snapshot().overlay)));
    }
    thread::spawn(move || work(Service::new(read_only, Config::path()), inbox, link, Arc::new(on_change)));
    handle
}

type Notify = Arc<dyn Fn() + Send + Sync>;

fn work(mut service: Service, inbox: Receiver<Command>, link: Handle, notify: Notify) {
    let mut keys: Option<Arc<AtomicBool>> = None;
    let publish = |service: &Service| {
        *link.shared.lock().unwrap_or_else(|e| e.into_inner()) = service.snap.clone();
        notify();
    };
    service.refresh(true);
    service.restore();
    publish(&service);
    let mut last_refresh = Instant::now();
    loop {
        let wanted = service.snap.config.special_keys && !service.snap.read_only;
        if wanted && keys.is_none() {
            let running = Arc::new(AtomicBool::new(true));
            keys = Some(running.clone());
            listen_for_keys(link.clone(), running, notify.clone());
        } else if !wanted {
            if let Some(running) = keys.take() {
                running.store(false, Ordering::Relaxed);
                events::stop();
            }
        }
        service.snap.recording = input::recorded();
        let restless = service.is_restless() || service.snap.recording.is_some();
        let between = if link.visible.load(Ordering::Relaxed) || restless { 1000 } else { 3000 };
        let wait = if restless { 250 } else { between };
        match inbox.recv_timeout(Duration::from_millis(wait)) {
            Ok(Command::Quit) | Err(RecvTimeoutError::Disconnected) => {
                service.finish();
                break;
            }
            Ok(mut command) => {
                // Dragging a colour or slider sends many changes; only the newest matters.
                let mut later = Vec::new();
                while let Ok(next) = inbox.try_recv() {
                    let replaces = matches!(
                        (&command, &next),
                        (Command::SetLighting(_), Command::SetLighting(_))
                            | (Command::SetScreenBrightness(_), Command::SetScreenBrightness(_))
                            | (Command::SetVolume(..), Command::SetVolume(..))
                    );
                    if replaces && later.is_empty() {
                        command = next;
                    } else {
                        later.push(next);
                    }
                }
                service.handle(command);
                for next in later {
                    if matches!(next, Command::Quit) {
                        service.finish();
                        return;
                    }
                    service.handle(next);
                }
            }
            Err(RecvTimeoutError::Timeout) if last_refresh.elapsed() < Duration::from_millis(between) => service.follow_light(),
            Err(RecvTimeoutError::Timeout) => {
                service.refresh(link.visible.load(Ordering::Relaxed));
                last_refresh = Instant::now();
            }
        }
        publish(&service);
    }
}

/// The same key press can arrive over USB and as a Windows event. Only the first counts.
#[derive(Default)]
struct Echo(Option<(Hotkey, bool, Instant)>);
impl Echo {
    fn is_new(&mut self, key: Hotkey, usb: bool, now: Instant) -> bool {
        let echo = self.0.is_some_and(|(k, from, at)| k == key && from != usb && now.duration_since(at) < Duration::from_millis(400));
        if !echo {
            self.0 = Some((key, usb, now));
        }
        !echo
    }
}

fn listen_for_keys(link: Handle, running: Arc<AtomicBool>, notify: Notify) {
    let echo = Arc::new(Mutex::new(Echo::default()));
    let on_key = Arc::new(move |key: Hotkey, usb: bool| {
        if !echo.lock().unwrap_or_else(|e| e.into_inner()).is_new(key, usb, Instant::now()) {
            return;
        }
        let action = link.shared.lock().unwrap_or_else(|e| e.into_inner()).config.action(key);
        if action == Action::OpenApp {
            link.request_open();
            notify();
        } else {
            link.send(Command::Key(key));
        }
    });
    if let Ok(driver) = Driver::open() {
        driver.greet();
    }
    let from_windows = on_key.clone();
    events::listen(move |key| from_windows(key, false));
    thread::spawn(move || {
        while running.load(Ordering::Relaxed) {
            let _ = aura::listen(|key| on_key(key, true), || running.load(Ordering::Relaxed));
            // The keyboard disappears briefly after sleep; try again shortly.
            thread::sleep(Duration::from_secs(2));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::acpi::fake::{Fake, Writes};

    fn strix() -> Laptop {
        Laptop::new("ROG Strix G16 G614PH", "AMD Ryzen 9 8940HX")
    }
    fn service(name: &str) -> (Service, Writes) {
        let path = std::env::temp_dir().join(format!("gmatrix-svc-{}-{name}", std::process::id())).join("config.json");
        let _ = std::fs::remove_file(&path);
        let ids = [id::PERFORMANCE_MODE, id::CPU_SUSTAINED, id::CPU_SLOW, id::CPU_FAST, id::GPU_BOOST];
        let fake = Fake::with(&ids.map(|i| (i, 0)));
        let writes = fake.writes.clone();
        let service = Service::with_acpi(Some(Box::new(fake)), strix(), false, path);
        (service, writes)
    }
    fn game(mode: u32) -> Game {
        Game { name: "G".into(), launch: "g".into(), path: "g".into(), mode: Some(mode), ..Default::default() }
    }

    #[test]
    fn mode_goes_first_then_curves_then_limits() {
        let (mut s, writes) = service("order");
        let mut p = s.snap.config.profile(tuning::TURBO).unwrap().clone();
        p.tuning.curves[0] = Some(Curve([0; 8]));
        p.tuning.cpu = Some([60, 80, 255]);
        s.handle(Command::SaveProfile(p));
        assert!(writes.lock().unwrap().is_empty(), "saving a mode that is not in use changes nothing");
        s.handle(Command::SetMode(tuning::TURBO));
        let w = writes.lock().unwrap();
        let order: Vec<u32> = w.iter().map(|x| x.0).collect();
        assert_eq!(order, [id::PERFORMANCE_MODE, id::CPU_CURVE, id::CPU_SUSTAINED, id::CPU_SLOW, id::CPU_FAST]);
        assert!(w[1].1[15] >= 45, "a silent curve must be raised when hot");
        assert_eq!(w[4].1, [*tuning::BOOSTED.end(), 0, 0, 0]);
    }

    #[test]
    fn saving_the_mode_in_use_applies_it() {
        let (mut s, writes) = service("inuse");
        s.handle(Command::SetMode(tuning::FIRST_MANUAL));
        let mut p = s.snap.config.profile(tuning::FIRST_MANUAL).unwrap().clone();
        p.tuning.gpu_boost = Some(15);
        s.handle(Command::SaveProfile(p));
        assert_eq!(writes.lock().unwrap().last().unwrap(), &(id::GPU_BOOST, vec![15, 0, 0, 0]));
        assert_eq!(s.snap.active(), Some(tuning::FIRST_MANUAL));
        s.handle(Command::RemoveManual(tuning::FIRST_MANUAL));
        assert!(s.snap.message.error);
    }

    #[test]
    fn a_game_profile_is_undone_when_the_game_closes() {
        let (mut s, writes) = service("game");
        s.game_changed(Some(game(tuning::TURBO)));
        assert_eq!(s.snap.active(), Some(tuning::TURBO));
        s.game_changed(Some(game(tuning::TURBO)));
        assert_eq!(writes.lock().unwrap().len(), 1, "a running game is applied once");
        s.game_changed(None);
        assert_eq!(s.snap.active(), Some(tuning::PERFORMANCE));
    }

    #[test]
    fn a_manual_change_during_a_game_is_respected() {
        let (mut s, _) = service("manual");
        s.game_changed(Some(game(tuning::TURBO)));
        s.handle(Command::SetMode(tuning::SILENT));
        s.game_changed(None);
        assert_eq!(s.snap.active(), Some(tuning::SILENT));
    }

    #[test]
    fn the_mode_is_remembered_because_the_firmware_cannot_tell() {
        let (mut s, _) = service("remember");
        assert_eq!(s.snap.active(), None);
        s.handle(Command::SetMode(tuning::TURBO));
        s.refresh(false);
        assert_eq!(s.snap.active(), Some(tuning::TURBO));
        let again = |path: &PathBuf| Service::with_acpi(None, strix(), true, path.clone()).snap.active();
        assert_eq!(again(&s.config_path), Some(tuning::TURBO));
        s.snap.config.active_boot = Some(1);
        s.save().unwrap();
        assert_eq!(again(&s.config_path), None, "a restart resets the mode");
    }

    #[test]
    fn overdrive_survives_a_refresh_rate_change() {
        let (mut s, writes) = service("overdrive");
        s.keep_overdrive = Some((true, Instant::now()));
        s.snap.overdrive = Some(false);
        s.follow_overdrive();
        s.follow_overdrive();
        assert_eq!(*writes.lock().unwrap(), [(id::PANEL_OVERDRIVE, vec![1, 0, 0, 0])]);
    }

    #[test]
    fn accessory_settings_are_shown_at_once_and_saved() {
        use crate::gear::{Form, Setting};
        let (mut s, _) = service("gear");
        let rate = Setting { what: What::Rate, value: 3, form: Form::Range { min: 0, max: 3, step: 1, unit: "" } };
        *s.gear.lock().unwrap() = vec![Gear { id: "a".into(), model: "1AD7".into(), lights: vec![Light::default()], settings: vec![rate], ..Default::default() }];
        s.handle(Command::SetGear("a".into(), What::Rate, 1));
        assert_eq!((s.snap.gear[0].get(What::Rate), s.snap.message.error), (Some(1), false));
        s.handle(Command::SetGearLight("a".into(), None, Light { brightness: 30, ..Default::default() }));
        s.handle(Command::SyncGear("a".into(), true));
        let saved = Config::load(&s.config_path).0.gear["1AD7"].clone();
        assert_eq!((saved.light.unwrap().brightness, saved.synced, saved.values), (30, true, vec![(What::Rate, 1)]));
        s.handle(Command::SetGear("a".into(), What::LiftOff, 1));
        assert!(std::mem::take(&mut s.snap.message.error), "it has no such setting");
        s.handle(Command::SetGear("gone".into(), What::Rate, 1));
        assert!(s.snap.message.error);
    }

    #[test]
    fn a_full_charge_happens_once() {
        let (mut s, writes) = service("charge");
        s.handle(Command::SetChargeLimit(5));
        s.handle(Command::SetChargeFullOnce(true));
        s.snap.battery.percent = Some(100);
        s.follow_charge();
        let limits: Vec<u8> = writes.lock().unwrap().iter().map(|w| w.1[0]).collect();
        assert_eq!(limits, [40, 100, 40]);
        assert!(!s.snap.config.charge_full_once);
    }

    #[test]
    fn read_only_blocks_every_change() {
        let (mut s, writes) = service("readonly");
        s.snap.read_only = true;
        let fake = Fake { writes: writes.clone(), ..Fake::with(&[(id::PERFORMANCE_MODE, 0), (id::GPU_ECO, 0), (id::GPU_MUX, 0)]) };
        s.acpi = Some(Box::new(ReadOnly(fake)));
        s.snap.services = vec![("ASUSOptimization", true)];
        for command in [
            Command::SetMode(tuning::TURBO),
            Command::SaveProfile(Profile::new(tuning::TURBO, "x", Mode::Turbo)),
            Command::SetGpu(GpuMode::Standard),
            Command::SetGpuOptimized(true),
            Command::SetLighting(Lighting::default()),
            Command::SetOverdrive(false),
            Command::SetFnLock(true),
            Command::SetChargeLimit(80),
            Command::SetChargeFullOnce(true),
            Command::SetVisual(Visual::Vivid),
            Command::SetScreenBrightness(50),
            Command::SetPanelSaver(true),
            Command::SetLidAwake(true),
            Command::SetWindowsKeyLock(true),
            Command::SetVolume(End::Speaker, Level::default()),
            Command::SetBoost(true),
            Command::SetGear("a".into(), What::Rate, 1),
            Command::SetGearLight("a".into(), None, Light::default()),
            Command::SyncGear("a".into(), true),
            Command::SetExtra(Extra::OptimalBrightness(1)),
            Command::SetExtra(Extra::LinkSavingOff(true)),
            Command::SetExtra(Extra::HibernateAfter(60)),
            Command::StartRecording,
            Command::PlayMacro(0),
            Command::StopApp(processes::App::default()),
            Command::StopGpuApps,
            Command::TrimMemory,
            Command::StopAsusServices,
            Command::SetStartWithWindows(true),
            Command::Key(Hotkey::MuteMicrophone),
            Command::Restart,
        ] {
            s.handle(command.clone());
            assert!(std::mem::take(&mut s.snap.message.error), "{command:?} must be refused");
        }
        assert!(writes.lock().unwrap().is_empty());
    }

    fn on(model: &str, name: &str, fake: Fake) -> (Service, Writes) {
        let path = std::env::temp_dir().join(format!("gmatrix-svc-{}-{name}", std::process::id())).join("config.json");
        let _ = std::fs::remove_file(&path);
        let (writes, laptop) = (fake.writes.clone(), Laptop::new(model, "AMD Ryzen 7"));
        (Service::with_acpi(Some(Box::new(Fitted::new(fake, laptop.clone()))), laptop, false, path), writes)
    }

    #[test]
    fn the_panel_and_the_gpu_follow_the_charger() {
        let has = [(id::OPTIMAL_BRIGHTNESS, 0), (id::CHARGER, 1), (id::GPU_ECO, 1)];
        let (mut s, writes) = on("ROG Strix G16 G614PH", "charger", Fake::with(&has));
        let sent = |writes: &Writes| std::mem::take(&mut *writes.lock().unwrap()).into_iter().map(|w| (w.0, w.1[0])).collect::<Vec<_>>();
        s.snap.battery.plugged_in = true;
        s.read_extras();
        s.follow_power();
        assert_eq!((s.snap.extras.optimal_brightness, s.snap.extras.on_usb_c), (Some(0), Some(false)));
        s.handle(Command::SetExtra(Extra::OptimalBrightness(2)));
        assert_eq!(sent(&writes), [(id::OPTIMAL_BRIGHTNESS, 0)]);
        s.snap.battery.plugged_in = false;
        s.follow_power();
        assert_eq!(sent(&writes), [(id::OPTIMAL_BRIGHTNESS, 1)]);
        // Optimized on a USB-C charger leaves the GPU off, and on the laptop's own turns it on.
        (s.snap.config.gpu_optimized, s.snap.config.eco_on_usb_c) = (true, true);
        s.snap.battery.plugged_in = true;
        s.snap.extras.on_usb_c = None;
        s.follow_power();
        assert!(s.gpu_due.is_some(), "it waits until the plug is known");
        s.snap.extras.on_usb_c = Some(true);
        s.follow_power();
        assert_eq!((sent(&writes), s.gpu_due), (vec![(id::OPTIMAL_BRIGHTNESS, 0)], None));
        s.snap.extras.on_usb_c = Some(false);
        s.follow_power();
        assert_eq!(sent(&writes), [(id::GPU_ECO, 0)]);
    }

    #[test]
    fn graphics_memory_waits_for_a_restart() {
        let mut fake = Fake::default();
        let mut raw = [0; 64];
        raw[..14].copy_from_slice(&[4, 0, 3, 0, 2, 0, 0, 0, 2, 0, 4, 0, 8, 0]);
        fake.long.insert(id::GRAPHICS_MEMORY, raw);
        let (mut s, writes) = on("ROG Strix G16 G614PH", "memory", fake);
        s.slow_read_extras();
        s.handle(Command::SetExtra(Extra::GraphicsMemory(2)));
        assert_eq!(*writes.lock().unwrap(), [(id::GRAPHICS_MEMORY, vec![4, 0, 0, 0])]);
        assert_eq!(s.snap.extras.memory_chosen, Some(2));
    }

    #[test]
    fn a_tuf_laptop_gets_what_it_has() {
        let has = [(id::PERFORMANCE_MODE, 0), (id::GPU_ECO, 0), (id::CPU_FAN, 25), (id::GPU_FAN, 0xFF), (id::LIGHT_COLOR, 0), (id::LIGHT_LEVEL, 0), (id::FN_LOCK, 0)];
        let (mut s, writes) = on("ASUS TUF Gaming A15 FA507NV", "tuf", Fake::with(&has));
        s.refresh(false);
        assert_eq!(s.snap.gpu_choices, [GpuMode::Eco, GpuMode::Standard]);
        assert_eq!((s.snap.fans[0], s.snap.fans[1], s.snap.fn_lock), (Some(2500), None, Some(true)));
        assert_eq!(s.snap.factory.len(), 3, "a typical curve stands in for the processor's fan");
        assert_eq!(Service::set_up_light(&s.laptop, s.firmware_light, &[]).lights, Lights::Firmware);
        s.handle(Command::SetGpu(GpuMode::Ultimate));
        assert!(s.snap.message.error && writes.lock().unwrap().is_empty());
        s.handle(Command::SetMode(tuning::TURBO));
        s.handle(Command::SetChargeLimit(70));
        s.handle(Command::SetChargeLimit(95));
        s.handle(Command::SetFnLock(true));
        let sent: Vec<(u32, u8)> = writes.lock().unwrap().iter().map(|w| (w.0, w.1[0])).collect();
        assert_eq!(sent, [(id::PERFORMANCE_MODE, 1), (id::CHARGE_LIMIT, 70), (id::CHARGE_LIMIT, 100), (id::FN_LOCK, 0)]);
        assert_eq!(s.snap.config.charge_limit, Some(100));
    }

    #[test]
    fn a_zenbook_gets_what_it_has() {
        let (mut s, writes) = on("ASUS Zenbook 14 UX3405MA", "zenbook", Fake::with(&[(id::OFFICE_MODE, 0), (id::CPU_FAN, 0), (id::LIGHT_LEVEL, 0)]));
        s.refresh(false);
        assert!(s.snap.mode_supported && s.snap.gpu_choices.is_empty() && s.snap.gpu_mode.is_none());
        assert!(s.snap.factory.is_empty() && !s.snap.power.cpu && s.snap.fn_lock == Some(false));
        assert_eq!(Service::set_up_light(&s.laptop, s.firmware_light, &[]).lights, Lights::Level);
        for mode in [tuning::SILENT, tuning::PERFORMANCE, tuning::TURBO] {
            s.handle(Command::SetMode(mode));
        }
        let sent: Vec<(u32, u8)> = writes.lock().unwrap().iter().map(|w| (w.0, w.1[0])).collect();
        assert_eq!(sent, [(id::OFFICE_MODE, 1), (id::OFFICE_MODE, 0), (id::OFFICE_MODE, 2)]);
    }

    #[test]
    fn a_laptop_without_the_driver_still_opens() {
        let path = std::env::temp_dir().join(format!("gmatrix-svc-{}-bare", std::process::id())).join("config.json");
        let mut s = Service::with_acpi(None, Laptop::new("ASUS TUF Gaming A15 FA507NV", ""), false, path);
        s.refresh(false);
        s.handle(Command::SetMode(tuning::TURBO));
        assert!(s.snap.message.error);
        s.snap.read_only = true;
        let report = s.report_text();
        assert!(report.contains("TUF Gaming") && report.contains("Latest problems"));
    }

    #[test]
    fn a_key_that_arrives_twice_counts_once() {
        let (mut echo, start) = (Echo::default(), Instant::now());
        let at = |ms| start + Duration::from_millis(ms);
        assert!(echo.is_new(Hotkey::NextMode, true, at(0)));
        assert!(!echo.is_new(Hotkey::NextMode, false, at(50)));
        assert!(echo.is_new(Hotkey::NextMode, true, at(200)), "a second press");
        assert!(echo.is_new(Hotkey::FnV, false, at(250)));
        assert!(echo.is_new(Hotkey::NextMode, false, at(900)));
    }
}
