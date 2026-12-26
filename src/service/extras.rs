//! The settings of the "Other" page: small things about power, memory and the graphics card.
use super::Service;
use crate::{
    Result,
    acpi::id,
    admin, display, graphics_memory::{self, GraphicsMemory}, processes, windows_power,
};
use std::{thread, time::{Duration, Instant}};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Extra {
    /// 0 off, 1 on, 2 only on battery.
    OptimalBrightness(u8),
    /// One of the choices the laptop offers.
    GraphicsMemory(usize),
    LinkSavingOff(bool),
    StandbyNetworkOff(bool),
    NvidiaServices(bool),
    StopGpuApps(bool),
    EcoOnUsbC(bool),
    AlwaysOnTop(bool),
    Clamshell(bool),
    /// Minutes, 0 is never.
    HibernateAfter(u32),
}

/// What the laptop and Windows say about these settings. `None` where they do not have one.
#[derive(Clone, Debug, Default)]
pub struct Extras {
    pub optimal_brightness: Option<u8>,
    pub graphics_memory: Option<GraphicsMemory>,
    /// A size chosen since the laptop started, which needs a restart.
    pub memory_chosen: Option<usize>,
    pub link_saving_off: Option<bool>,
    pub standby_network_off: Option<bool>,
    pub nvidia_services: bool,
    /// The firmware can tell which plug the power comes from.
    pub tells_charger: bool,
    pub on_usb_c: Option<bool>,
    pub hibernate_after: Option<u32>,
}

impl Service {
    pub(super) fn read_extras(&mut self) {
        let Some(acpi) = self.acpi.as_deref() else { return };
        let charger = acpi.value(id::CHARGER);
        let dims = acpi.value(id::OPTIMAL_BRIGHTNESS);
        let x = &mut self.snap.extras;
        x.tells_charger = charger.is_some();
        x.on_usb_c = charger.filter(|v| *v > 0 && self.snap.battery.plugged_in).map(|v| v & 1 == 0);
        let follows_power = self.snap.config.optimal_brightness == Some(2);
        x.optimal_brightness = dims.map(|v| if follows_power { 2 } else { (v == 1) as u8 });
    }

    pub(super) fn slow_read_extras(&mut self) {
        let x = &mut self.snap.extras;
        x.link_saving_off = windows_power::link_saving().map(|v| v == 0);
        x.standby_network_off = windows_power::standby_network().map(|v| v == [0, 0]);
        x.hibernate_after = windows_power::hibernate_after();
        x.nvidia_services = !admin::nvidia_services().is_empty();
        if self.laptop.amd_cpu && x.memory_chosen.is_none() {
            x.graphics_memory = self.acpi.as_deref().and_then(graphics_memory::read);
        }
        let result = self.follow_clamshell();
        self.report(result);
        let late = self.late.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some(problem) = late {
            self.say(problem, true);
        }
    }

    pub(super) fn set_extra(&mut self, extra: Extra) -> Result<Option<String>> {
        self.writable()?;
        let on_off = |on: bool| if on { "on" } else { "off" };
        let text = match extra {
            Extra::OptimalBrightness(choice) => {
                let on = if choice == 2 { !self.snap.battery.plugged_in } else { choice == 1 };
                self.acpi()?.set(id::OPTIMAL_BRIGHTNESS, on as u32)?;
                self.snap.config.optimal_brightness = Some(choice.min(2));
                self.snap.extras.optimal_brightness = Some(choice.min(2));
                format!("Optimal display brightness is {}.", ["off", "on", "on when the laptop runs on battery"][choice.min(2) as usize])
            }
            Extra::GraphicsMemory(choice) => {
                let memory = self.snap.extras.graphics_memory.clone().ok_or("This laptop cannot change its graphics memory.")?;
                graphics_memory::set(self.acpi()?, &memory, choice)?;
                self.snap.extras.memory_chosen = Some(choice);
                format!("{} is set for the integrated graphics. Restart the laptop to finish.", memory.choices[choice].name())
            }
            Extra::LinkSavingOff(on) => {
                if on {
                    let now = windows_power::link_saving().ok_or("Windows does not have this setting.")?;
                    windows_power::set_link_saving(0)?;
                    self.snap.config.link_saving_before = Some(now).filter(|v| *v != 0);
                } else {
                    windows_power::set_link_saving(self.snap.config.link_saving_before.take().unwrap_or(2))?;
                }
                self.snap.extras.link_saving_off = Some(on);
                format!("PCIe power saving is {} while plugged in.", on_off(!on))
            }
            Extra::StandbyNetworkOff(on) => {
                if on {
                    let now = windows_power::standby_network().ok_or("This laptop does not have Modern Standby.")?;
                    windows_power::set_standby_network([0, 0])?;
                    self.snap.config.standby_network_before = Some(now).filter(|v| *v != [0, 0]);
                } else {
                    windows_power::set_standby_network(self.snap.config.standby_network_before.take().unwrap_or([1, 2]))?;
                }
                self.snap.extras.standby_network_off = Some(on);
                format!("The network is {} while the laptop sleeps.", if on { "off" } else { "available" })
            }
            Extra::NvidiaServices(on) => {
                self.snap.config.nvidia_services = on;
                let eco = self.snap.gpu_mode == Some(crate::gpu::GpuMode::Eco);
                self.follow_nvidia(eco && on, Duration::ZERO);
                format!("NVIDIA's services {}.", if on { "stop while the GPU is off" } else { "keep running" })
            }
            Extra::StopGpuApps(on) => {
                self.snap.config.stop_gpu_apps = on;
                format!("Apps that use the GPU {} when it is turned off.", if on { "are stopped" } else { "are left alone" })
            }
            Extra::EcoOnUsbC(on) => {
                self.snap.config.eco_on_usb_c = on;
                self.gpu_due = self.snap.config.gpu_optimized.then(Instant::now);
                format!("Optimized {} on a USB-C charger.", if on { "keeps the GPU off" } else { "turns the GPU on" })
            }
            Extra::AlwaysOnTop(on) => {
                self.snap.config.always_on_top = on;
                format!("GMatrix {} above other windows.", if on { "stays" } else { "no longer stays" })
            }
            Extra::Clamshell(on) => {
                self.snap.config.clamshell = on;
                if on { self.follow_clamshell()? } else { self.give_lid_back()? }
                self.snap.lid_awake = false;
                format!("Automatic clamshell mode is {}.", on_off(on))
            }
            Extra::HibernateAfter(minutes) => {
                windows_power::set_hibernate_after(minutes)?;
                self.snap.extras.hibernate_after = Some(minutes);
                if minutes == 0 { "The laptop no longer hibernates by itself.".into() } else { "The time to hibernate is set.".into() }
            }
        };
        self.save()?;
        Ok(Some(text))
    }

    /// Things that depend on the charger. The panel first, as it is seen at once.
    pub(super) fn follow_supply(&mut self) {
        if self.snap.config.optimal_brightness == Some(2) && self.snap.extras.optimal_brightness.is_some() {
            let on = !self.snap.battery.plugged_in;
            let result = self.acpi().and_then(|a| a.set(id::OPTIMAL_BRIGHTNESS, on as u32));
            self.report(result);
        }
        if self.snap.config.lighting.depends_on_power() && self.snap.lights != crate::aura::Lights::None && self.snap.rival.is_none() && !cfg!(test) {
            let result = self.set_lighting(self.snap.config.lighting);
            self.report(result);
        }
    }

    /// "Optimized" waits until the laptop knows which plug it is on, but not for long.
    pub(super) fn follow_gpu(&mut self) {
        let Some(since) = self.gpu_due else { return };
        let unknown = self.snap.battery.plugged_in && self.snap.extras.tells_charger && self.snap.extras.on_usb_c.is_none();
        if self.snap.config.eco_on_usb_c && unknown && since.elapsed() < Duration::from_secs(10) {
            return;
        }
        self.gpu_due = None;
        if self.snap.config.gpu_optimized {
            let result = self.auto_gpu();
            self.report(result);
        }
    }

    pub(super) fn wants_gpu(&self) -> bool {
        self.snap.battery.plugged_in && !(self.snap.config.eco_on_usb_c && self.snap.extras.on_usb_c == Some(true))
    }

    /// Stops what still uses the GPU, so that it can be turned off.
    pub(super) fn clear_gpu(&mut self) {
        if !self.snap.config.stop_gpu_apps || cfg!(test) {
            return;
        }
        self.list_apps();
        for app in self.snap.apps.iter().filter(|a| a.on_gpu) {
            let _ = processes::stop(&self.sensors.system, app);
        }
        self.list_apps();
    }

    /// Stops NVIDIA's services with the GPU, and starts those it stopped again. Windows asks for approval,
    /// so this happens on its own thread.
    pub(super) fn follow_nvidia(&mut self, eco: bool, wait: Duration) {
        let config = &mut self.snap.config;
        let stop = eco && config.nvidia_services;
        if stop == config.nvidia_stopped {
            return;
        }
        config.nvidia_stopped = stop;
        if cfg!(test) {
            return;
        }
        let late = self.late.clone();
        thread::spawn(move || {
            thread::sleep(wait);
            // A restart brings the services back too.
            if admin::nvidia_services().iter().all(|(_, running)| *running != stop) {
                return;
            }
            if let Err(e) = admin::request(&[if stop { "stop-nvidia" } else { "start-nvidia" }.into()]) {
                *late.lock().unwrap_or_else(|e| e.into_inner()) = Some(format!("NVIDIA's services: {e}"));
            }
        });
    }

    /// Lets the lid close without sleep, but only while a monitor and the charger are connected.
    fn follow_clamshell(&mut self) -> Result<()> {
        if !self.snap.config.clamshell || self.snap.read_only || cfg!(test) {
            return Ok(());
        }
        let wanted = self.snap.battery.plugged_in && display::external_screen();
        let now = windows_power::lid_action();
        if !wanted {
            return self.give_lid_back();
        }
        if now != Some(0) {
            windows_power::set_lid_action(0)?;
            self.snap.config.lid_before = now;
            self.save()?;
        }
        Ok(())
    }

    pub(super) fn give_lid_back(&mut self) -> Result<()> {
        if let Some(before) = self.snap.config.lid_before.take() {
            windows_power::set_lid_action(before)?;
            self.save()?;
        }
        Ok(())
    }
}
