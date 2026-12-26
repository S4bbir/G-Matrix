//! The background service. It is the only place that touches hardware: the window
//! sends it [`Command`]s and draws the [`Snapshot`]s it publishes.
use crate::{
    Result,
    acpi::{Acpi, Driver, ReadOnly, id},
    admin,
    audio::{self, End, Level},
    boost,
    aura::{self, Effect, Hotkey, Lighting},
    lamps,
    painter::{Painter, Scene},
    config::{Action, Config, Game},
    display::{self, Panel},
    fans::{self, Curve, Fan, Mode},
    gpu::{self, GpuMode, Situation, Step},
    hid,
    input::{self, Macro},
    library, processes,
    sensors::{self, Battery, Cpu, Gpu, Sensors},
    system,
    tuning::{self, Profile, WINDOWS},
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
    SetLightTimeout { seconds: u32, battery_only: bool },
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
    SetOverlay(bool),
    StopAsusServices,
    StartAsusServices,
    SetRestoreOnStart(bool),
    SetSpecialKeys(bool),
    SetCloseToTray(bool),
    SetStartWithWindows(bool),
    Key(Hotkey),
    Quit,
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
    pub gpu: Option<Gpu>,
    pub fans: [Option<u32>; 3],
    pub mode_supported: bool,
    /// The operating mode G-Matrix set last. The firmware cannot say which mode is on:
    /// reading it only tells that the laptop has modes.
    pub mode: Option<u32>,
    pub power_limits: bool,
    pub gpu_boost: bool,
    pub gpu_temp_target: bool,
    pub battery: Battery,
    pub gpu_mode: Option<GpuMode>,
    pub restart_pending: bool,
    pub panel: Option<Panel>,
    pub screen_brightness: Option<u8>,
    pub overdrive: Option<bool>,
    pub boot_sound: Option<bool>,
    pub fn_lock: Option<bool>,
    pub charge_limit_supported: bool,
    pub keyboard: bool,
    /// ASUS USB and built-in devices by name.
    pub devices: Vec<(u16, String)>,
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
    pub config: Config,
    pub message: Message,
}

impl Snapshot {
    /// The operating mode in use, or `None` when G-Matrix has not set one since the laptop started.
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
    /// The keyboard was darkened because nobody is typing.
    dark: bool,
    /// Draws the effects the keyboard cannot do alone.
    painter: Option<Painter>,
    /// GPU clock offsets in force.
    offsets: (i32, i32),
    overlay: Option<Child>,
    /// The overdrive setting to hold after a refresh rate change.
    keep_overdrive: Option<(bool, Instant)>,
}

impl Service {
    pub fn new(read_only: bool, config_path: PathBuf) -> Self {
        let (acpi, error): (Option<Box<dyn Acpi>>, _) = match Driver::open() {
            Ok(driver) if read_only => (Some(Box::new(ReadOnly(driver))), None),
            Ok(driver) => (Some(Box::new(driver)), None),
            Err(e) => (None, Some(e)),
        };
        let mut service = Self::with_acpi(acpi, read_only, config_path);
        service.snap.driver_error = error;
        service
    }

    fn with_acpi(acpi: Option<Box<dyn Acpi>>, read_only: bool, config_path: PathBuf) -> Self {
        let (config, warning) = Config::load(&config_path);
        let mut snap = Snapshot { read_only, config, model: system::model(), bios: system::bios(), ..Default::default() };
        // The laptop forgets its mode when it restarts.
        snap.mode = snap.config.active.filter(|_| snap.config.active_boot.is_some_and(|b| system::same_boot(b, system::boot_time())));
        if let Some(text) = warning {
            snap.message = Message { number: 1, text, error: true };
        }
        if let Some(acpi) = &acpi {
            for mode in Mode::ALL {
                for fan in Fan::ALL {
                    if let Some(curve) = fans::factory_curve(acpi.as_ref(), fan, mode) {
                        snap.factory.insert((mode, fan), curve);
                    }
                }
            }
            snap.mode_supported = acpi.value(id::PERFORMANCE_MODE).is_some();
            snap.power_limits = acpi.value(id::CPU_SUSTAINED).is_some() && acpi.value(id::CPU_SLOW).is_some();
            snap.gpu_boost = acpi.value(id::GPU_BOOST).is_some();
            snap.gpu_temp_target = acpi.value(id::GPU_TEMP_TARGET).is_some();
            snap.charge_limit_supported = acpi.read(id::CHARGE_LIMIT, 0).is_ok();
        }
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
            dark: false,
            painter: None,
            offsets: (0, 0),
            overlay: None,
            keep_overdrive: None,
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
        self.snap.message = Message { number: self.snap.message.number + 1, text: text.into(), error };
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
        self.snap.battery = sensors::battery();
        if let Some(acpi) = self.acpi.as_deref() {
            self.snap.cpu_temp = acpi.value(id::CPU_TEMP);
            self.snap.fans = Fan::ALL.map(|f| fans::speed(acpi, f));
            self.snap.gpu_mode = gpu::current(acpi);
            self.snap.overdrive = acpi.value(id::PANEL_OVERDRIVE).map(|v| v == 1);
            self.snap.boot_sound = acpi.value(id::BOOT_SOUND).map(|v| v == 1);
            // Only bit 0 is the state; bit 1 says the laptop has the feature.
            self.snap.fn_lock = acpi.value(id::FN_LOCK).map(|v| v & 1 == 1);
        }
        // Reading the NVIDIA GPU would keep it awake for nothing while nobody is looking.
        let watched = visible || self.snap.logging.is_some();
        self.snap.gpu = if watched && self.snap.gpu_mode != Some(GpuMode::Eco) {
            self.sensors.gpu()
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
        self.snap.overlay = self.overlay.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None)));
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
        self.snap.lid_awake = windows_power::lid_action() == Some(0);
        if visible {
            self.snap.services = admin::asus_services();
        }
        let boot = system::boot_time();
        self.snap.restart_pending = self.snap.config.gpu_switch_boot.is_some_and(|b| system::same_boot(b, boot));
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
    fn look_for_devices(&self) {
        if self.looking.swap(true, Ordering::Relaxed) {
            return;
        }
        let (found, looking) = (self.devices.clone(), self.looking.clone());
        thread::spawn(move || {
            let devices = hid::asus_devices();
            *found.lock().unwrap_or_else(|e| e.into_inner()) = devices;
            looking.store(false, Ordering::Relaxed);
        });
    }

    fn read_devices(&mut self) {
        let devices = self.devices.lock().unwrap_or_else(|e| e.into_inner());
        self.snap.keyboard = aura::is_lit(&devices);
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
        if aura::available() {
            problems.extend(aura::apply(&config.lighting).err());
        }
        problems.extend(visual::apply(config.visual).err());
        if let Some(first) = problems.into_iter().next() {
            self.say(first, true);
        }
    }

    /// Applies an operating mode. Only a click may ask for administrator approval.
    fn apply_mode(&mut self, mode: u32, asked: bool) -> Result<()> {
        let profile = self.snap.config.profile(mode).cloned().ok_or("That operating mode no longer exists.")?;
        tuning::apply(self.acpi()?, &profile)?;
        self.snap.mode = Some(mode);
        self.snap.config.active = Some(mode);
        self.snap.config.active_boot = Some(system::boot_time());
        let tuning = profile.tuning;
        // Tests use a stand-in for the laptop and must not change Windows either.
        if cfg!(test) {
            return Ok(());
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
        Ok(())
    }

    fn follow_power(&mut self) {
        let now = self.snap.battery.plugged_in;
        let changed = self.was_plugged_in.replace(now).is_some_and(|before| before != now);
        if !changed || self.snap.read_only {
            return;
        }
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
        if self.snap.config.gpu_optimized {
            let result = self.auto_gpu();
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

    /// "Optimized": NVIDIA GPU off on battery, on when plugged in. Never touches Ultimate.
    fn auto_gpu(&mut self) -> Result<()> {
        let target = if self.snap.battery.plugged_in { GpuMode::Standard } else { GpuMode::Eco };
        let current = gpu::current(self.acpi()?);
        if current == Some(target) || !matches!(current, Some(GpuMode::Eco | GpuMode::Standard)) {
            return Ok(());
        }
        self.switch_gpu(target).map(|_| ())
    }

    fn switch_gpu(&mut self, target: GpuMode) -> Result<String> {
        let now = Situation {
            mode: gpu::current(self.acpi()?).ok_or("This laptop does not support switching graphics modes.")?,
            restart_pending: self.snap.restart_pending,
            panel_on_nvidia: display::panel_on_nvidia(),
        };
        let step = gpu::plan(&now, target)?;
        self.writable()?;
        if step == Step::SetEco(true) {
            self.sensors.release_gpu();
            self.snap.gpu = None;
        }
        gpu::run(self.acpi()?, step)?;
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
        if !self.snap.keyboard || self.snap.read_only || self.snap.rival.is_some() {
            return;
        }
        let c = &self.snap.config;
        let applies = c.light_timeout > 0 && !(c.light_timeout_battery_only && self.snap.battery.plugged_in);
        let unused = applies && input::idle_seconds() >= c.light_timeout;
        if unused != self.dark {
            let level = if unused { 0 } else { c.lighting.brightness };
            if aura::set_brightness(level).is_ok() {
                self.dark = unused;
            }
        }
        if !self.snap.config.lighting.effect.is_live() {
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
        let mut light = self.snap.config.lighting;
        if self.dark || light.brightness == 0 || !light.states.awake {
            (light.effect, light.colors) = (Effect::Zones, [[0; 3]; 4]);
        }
        Scene {
            light,
            cpu_temp: self.snap.cpu_temp.unwrap_or(45),
            battery: self.snap.battery.percent.unwrap_or(100),
            gpu: self.snap.gpu_mode,
        }
    }

    /// Gives the keyboard and the screen back when G-Matrix closes.
    fn finish(&mut self) {
        self.close_overlay();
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
        aura::apply(&light)?;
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
                profile.tuning = profile.tuning.made_safe();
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
                    return Err("Switch to Standard and restart first. The screen is running on the NVIDIA GPU.".into());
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
                self.acpi()?.set(id::FN_LOCK, on as u32)?;
                self.snap.fn_lock = Some(on);
                Ok(None)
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
                let limit = limit.clamp(40, 100);
                self.acpi()?.set(id::CHARGE_LIMIT, limit as u32)?;
                self.snap.config.charge_limit = Some(limit);
                self.snap.config.charge_full_once = false;
                self.save()?;
                done(format!("The battery will stop charging at {limit}%."))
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
                if on {
                    self.snap.config.lid_before = Some(now).filter(|a| *a != 0);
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
            Command::SetLightTimeout { seconds, battery_only } => {
                self.snap.config.light_timeout = seconds;
                self.snap.config.light_timeout_battery_only = battery_only;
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
            Command::SetOverlay(on) => {
                self.close_overlay();
                if on {
                    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
                    let child = std::process::Command::new(exe).arg("--overlay").creation_flags(0x0800_0000).spawn();
                    self.overlay = Some(child.map_err(|e| format!("The monitor could not start: {e}"))?);
                }
                self.snap.overlay = on;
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
                    return Err("G-Matrix has not stopped any ASUS services.".into());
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

    fn close_overlay(&mut self) {
        if let Some(mut child) = self.overlay.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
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
            // ASUS's own service handles these when it runs.
            Hotkey::Touchpad | Hotkey::Sleep | Hotkey::ScreenDimmer | Hotkey::ScreenBrighter
                if self.snap.services.contains(&("ASUSOptimization", true)) =>
            {
                Ok(None)
            }
            Hotkey::Touchpad => self.run(Command::ToggleTouchpad),
            Hotkey::Sleep => {
                input::press(&[0x5F]);
                Ok(None)
            }
            Hotkey::ScreenDimmer | Hotkey::ScreenBrighter => {
                let now = visual::brightness().unwrap_or(50);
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
                let at = Effect::ALL.iter().position(|e| *e == light.effect).unwrap_or(0);
                light.effect = Effect::ALL[(at + 1) % Effect::ALL.len()];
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

fn listen_for_keys(link: Handle, running: Arc<AtomicBool>, notify: Notify) {
    thread::spawn(move || {
        while running.load(Ordering::Relaxed) {
            let _ = aura::listen(
                |key| {
                    let action = link.shared.lock().unwrap_or_else(|e| e.into_inner()).config.action(key);
                    if action == Action::OpenApp {
                        link.request_open();
                        notify();
                    } else {
                        link.send(Command::Key(key));
                    }
                },
                || running.load(Ordering::Relaxed),
            );
            // The keyboard disappears briefly after sleep; try again shortly.
            thread::sleep(Duration::from_secs(2));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    type Writes = Arc<Mutex<Vec<(u32, Vec<u8>)>>>;
    struct Fake(Writes, HashMap<u32, u16>);
    impl Acpi for Fake {
        fn read(&self, device: u32, _: u32) -> Result<[u8; 16]> {
            let value = self.1.get(&device).ok_or("absent")?;
            let mut out = [0; 16];
            out[..4].copy_from_slice(&(0x0001_0000 | *value as u32).to_le_bytes());
            Ok(out)
        }
        fn write(&self, device: u32, payload: &[u8]) -> Result<()> {
            self.0.lock().unwrap().push((device, payload.to_vec()));
            Ok(())
        }
    }

    fn service(name: &str) -> (Service, Writes) {
        let writes = Writes::default();
        let path = std::env::temp_dir().join(format!("gmatrix-svc-{}-{name}", std::process::id())).join("config.json");
        let _ = std::fs::remove_file(&path);
        let ids = [id::PERFORMANCE_MODE, id::CPU_SUSTAINED, id::CPU_SLOW, id::CPU_FAST, id::GPU_BOOST];
        let fake = Fake(writes.clone(), ids.into_iter().map(|i| (i, 0)).collect());
        let service = Service::with_acpi(Some(Box::new(fake)), false, path);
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
        let again = |path: &PathBuf| Service::with_acpi(None, true, path.clone()).snap.active();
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
        let ids = HashMap::from([(id::PERFORMANCE_MODE, 0), (id::GPU_ECO, 0), (id::GPU_MUX, 0)]);
        s.acpi = Some(Box::new(ReadOnly(Fake(writes.clone(), ids))));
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
}
