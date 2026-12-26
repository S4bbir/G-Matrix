//! The real-time monitor on top of games: its settings, and its window as Windows sees it.
//!
//! The monitor is a process of its own. It and the settings page share one file.
use crate::{Result, config::{Config, Game}, library};
use serde::{Deserialize, Serialize};
use std::{fs, mem, path::{Path, PathBuf}, ptr, sync::atomic::{AtomicBool, Ordering}};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND, POINT, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect, MonitorFromWindow},
    System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

/// What the monitor shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Blocks {
    pub fps: bool,
    pub temperatures: bool,
    pub fan: bool,
    pub chart: bool,
    pub power: bool,
    pub load: bool,
    pub memory: bool,
    pub labels: bool,
    pub clocks: bool,
    pub battery: Show,
}
impl Default for Blocks {
    fn default() -> Self {
        Preset::Default.blocks()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Show {
    Never,
    OnBattery,
    Always,
}
impl Show {
    pub fn next(self) -> Self {
        match self {
            Show::Never => Show::OnBattery,
            Show::OnBattery => Show::Always,
            Show::Always => Show::Never,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Preset {
    Light,
    Default,
    Full,
    Complete,
}
impl Preset {
    pub const ALL: [Preset; 4] = [Preset::Light, Preset::Default, Preset::Full, Preset::Complete];
    pub fn name(self) -> &'static str {
        match self {
            Preset::Light => "Light",
            Preset::Default => "Default",
            Preset::Full => "Full",
            Preset::Complete => "Complete",
        }
    }
    pub fn blocks(self) -> Blocks {
        let at_least = |p: Preset| self as u8 >= p as u8;
        Blocks {
            fps: true,
            temperatures: true,
            power: true,
            fan: at_least(Preset::Default),
            chart: at_least(Preset::Default),
            load: at_least(Preset::Full),
            memory: at_least(Preset::Complete),
            labels: at_least(Preset::Complete),
            clocks: at_least(Preset::Complete),
            battery: if self == Preset::Light { Show::Never } else { Show::OnBattery },
        }
    }
}

/// A corner of the monitor on the desktop, in pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub x: i32,
    pub y: i32,
    /// `x` is the right edge, which stays where it is when the monitor changes its width.
    pub right: bool,
}

pub const SIZES: std::ops::RangeInclusive<u32> = 50..=300;
pub const SIZE_STEP: u32 = 10;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub blocks: Blocks,
    /// In percent.
    pub size: u32,
    /// Of the background, in percent. The readings stay solid.
    pub transparency: u32,
    pub cpu: [u8; 3],
    pub gpu: [u8; 3],
    pub place: Option<Place>,
    pub only_games: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self { blocks: Blocks::default(), size: 100, transparency: 25, cpu: [60, 220, 255], gpu: [0, 255, 80], place: None, only_games: false }
    }
}
impl Settings {
    pub fn path() -> PathBuf {
        Config::path().with_file_name("overlay.json")
    }
    /// A missing or damaged file gives the usual settings.
    pub fn load(path: &Path) -> Self {
        let mut s: Self = fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        s.size = s.size.clamp(*SIZES.start(), *SIZES.end());
        s.transparency = s.transparency.min(100);
        s
    }
    pub fn save(&self, path: &Path) -> Result<()> {
        let write = || -> std::io::Result<()> {
            if let Some(folder) = path.parent() {
                fs::create_dir_all(folder)?;
            }
            // Its own name for each process, because both can save.
            let temp = path.with_extension(format!("{}.tmp", std::process::id()));
            fs::write(&temp, serde_json::to_vec_pretty(self)?)?;
            fs::rename(temp, path)
        };
        write().map_err(|e| format!("The monitor's settings could not be saved: {e}"))
    }
    /// Changes the saved settings without losing what the other process changed.
    pub fn change(path: &Path, change: impl FnOnce(&mut Self)) -> Self {
        let mut s = Self::load(path);
        change(&mut s);
        let _ = s.save(path);
        s
    }
    pub fn preset(&self) -> Option<Preset> {
        Preset::ALL.into_iter().find(|p| p.blocks() == self.blocks)
    }
    pub fn next_preset(&mut self) {
        let at = self.preset().map_or(0, |p| p as usize + 1);
        self.blocks = Preset::ALL[at % Preset::ALL.len()].blocks();
    }
    pub fn resize(&mut self, steps: i32) {
        let wanted = self.size as i32 + steps * SIZE_STEP as i32;
        self.size = wanted.clamp(*SIZES.start() as i32, *SIZES.end() as i32) as u32;
    }
}

/// Programs that fill the screen without being games.
const NO_GAMES: [&str; 20] = [
    "explorer.exe", "chrome.exe", "msedge.exe", "firefox.exe", "opera.exe", "brave.exe", "vivaldi.exe", "vlc.exe", "mpv.exe", "mpc-hc64.exe",
    "powerpnt.exe", "lockapp.exe", "searchhost.exe", "startmenuexperiencehost.exe", "shellexperiencehost.exe", "shellhost.exe",
    "applicationframehost.exe", "snippingtool.exe", "code.exe", "claude.exe",
];

/// The program the user is in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Front {
    pub process: u32,
    pub exe: PathBuf,
    pub whole_screen: bool,
}
impl Front {
    pub fn now() -> Option<Self> {
        unsafe {
            let window = GetForegroundWindow();
            let mut process = 0;
            GetWindowThreadProcessId(window, &mut process);
            if window.is_null() || process == 0 {
                return None;
            }
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process);
            let (mut name, mut length) = ([0u16; 1024], 1024);
            let known = !handle.is_null() && QueryFullProcessImageNameW(handle, 0, name.as_mut_ptr(), &mut length) != 0;
            if !handle.is_null() {
                CloseHandle(handle);
            }
            let exe = if known { String::from_utf16_lossy(&name[..length as usize]) } else { String::new() };
            let mut r: RECT = mem::zeroed();
            GetWindowRect(window, &mut r);
            let m = screen(MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST));
            let whole_screen = r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom;
            Some(Self { process, exe: exe.into(), whole_screen })
        }
    }
    pub fn is_game(&self, library: &[Game]) -> bool {
        let name = self.exe.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        let known = library.iter().any(|g| library::is_inside(&self.exe, &g.path));
        known || (self.whole_screen && !name.is_empty() && !NO_GAMES.contains(&name.as_str()))
    }
}

fn screen(monitor: windows_sys::Win32::Graphics::Gdi::HMONITOR) -> RECT {
    unsafe {
        let mut info: MONITORINFO = mem::zeroed();
        info.cbSize = mem::size_of_val(&info) as u32;
        GetMonitorInfoW(monitor, &mut info);
        info.rcMonitor
    }
}

pub fn cursor() -> (i32, i32) {
    let mut p = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}
fn held(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(key as i32) < 0 }
}
/// Ctrl, Shift and Alt together let the mouse reach the monitor.
pub fn keys_held() -> bool {
    held(VK_CONTROL) && held(VK_SHIFT) && held(VK_MENU)
}
pub fn button_held() -> bool {
    held(VK_LBUTTON)
}

/// The monitor's window.
#[derive(Clone, Copy)]
pub struct Window(HWND);
unsafe impl Send for Window {}

impl Window {
    pub fn find(title: &str) -> Option<Self> {
        let title: Vec<u16> = title.encode_utf16().chain([0]).collect();
        let window = unsafe { FindWindowW(ptr::null(), title.as_ptr()) };
        (!window.is_null()).then_some(Self(window))
    }
    /// Lets clicks through to the program below, or takes them.
    pub fn set_clicks_through(&self, through: bool) {
        unsafe {
            let base = (WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST) as isize;
            let now = GetWindowLongPtrW(self.0, GWL_EXSTYLE);
            let wanted = if through { now | base | WS_EX_TRANSPARENT as isize } else { (now | base) & !(WS_EX_TRANSPARENT as isize) };
            if now != wanted {
                SetWindowLongPtrW(self.0, GWL_EXSTYLE, wanted);
            }
            // Without this a layered window stays invisible.
            SetLayeredWindowAttributes(self.0, 0, 255, LWA_ALPHA);
        }
    }
    pub fn rect(&self) -> [i32; 4] {
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        unsafe { GetWindowRect(self.0, &mut r) };
        [r.left, r.top, r.right, r.bottom]
    }
    pub fn show(&self, on: bool) {
        unsafe {
            if (IsWindowVisible(self.0) != 0) != on {
                ShowWindow(self.0, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
            }
        }
    }
    /// Moves the window, kept inside its screen and above the others.
    pub fn put(&self, x: i32, y: i32) {
        let [left, top, right, bottom] = self.rect();
        let (width, height) = (right - left, bottom - top);
        let near = RECT { left: x, top: y, right: x + width, bottom: y + height };
        let m = screen(unsafe { MonitorFromRect(&near, MONITOR_DEFAULTTONEAREST) });
        let [x, y] = keep_inside([x, y], [width, height], [m.left, m.top, m.right, m.bottom]);
        unsafe { SetWindowPos(self.0, HWND_TOPMOST, x, y, 0, 0, SWP_NOSIZE | SWP_NOACTIVATE) };
    }
    pub fn put_at(&self, place: Place) {
        let [left, _, right, _] = self.rect();
        self.put(if place.right { place.x - (right - left) } else { place.x }, place.y);
    }
    /// Where the window is now, held by the edge nearer to the side of the screen.
    pub fn place(&self) -> Place {
        let [left, top, right, _] = self.rect();
        let m = screen(unsafe { MonitorFromWindow(self.0, MONITOR_DEFAULTTONEAREST) });
        let on_right = (left + right) / 2 > (m.left + m.right) / 2;
        Place { x: if on_right { right } else { left }, y: top, right: on_right }
    }
}

fn keep_inside(at: [i32; 2], size: [i32; 2], screen: [i32; 4]) -> [i32; 2] {
    let axis = |i: usize| at[i].min(screen[i + 2] - size[i]).max(screen[i]);
    [axis(0), axis(1)]
}

/// Another program, such as G-Helper, uses Ctrl+Shift+Alt+O already.
pub static HOTKEY_TAKEN: AtomicBool = AtomicBool::new(false);

/// Calls `pressed` for each Ctrl+Shift+Alt+O, wherever the user is. Returns at once.
pub fn on_hotkey(pressed: impl Fn() + Send + 'static) {
    std::thread::spawn(move || unsafe {
        while RegisterHotKey(ptr::null_mut(), 1, MOD_CONTROL | MOD_SHIFT | MOD_ALT | MOD_NOREPEAT, 'O' as u32) == 0 {
            HOTKEY_TAKEN.store(true, Ordering::Relaxed);
            std::thread::sleep(std::time::Duration::from_secs(5));
        }
        HOTKEY_TAKEN.store(false, Ordering::Relaxed);
        let mut message: MSG = mem::zeroed();
        while GetMessageW(&mut message, ptr::null_mut(), 0, 0) > 0 {
            if message.message == WM_HOTKEY {
                pressed();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_build_on_each_other() {
        let mut s = Settings::default();
        assert_eq!(s.preset(), Some(Preset::Default));
        for wanted in [Preset::Full, Preset::Complete, Preset::Light, Preset::Default] {
            s.next_preset();
            assert_eq!(s.preset(), Some(wanted));
        }
        s.blocks.clocks = true;
        assert_eq!(s.preset(), None, "an own choice is no preset");
        s.resize(-90);
        assert_eq!(s.size, *SIZES.start());
        assert_eq!(Show::Never.next().next().next(), Show::Never);
    }

    #[test]
    fn settings_are_shared_through_the_file() {
        let path = std::env::temp_dir().join(format!("gmatrix-overlay-{}", std::process::id())).join("overlay.json");
        assert_eq!(Settings::load(&path), Settings::default());
        Settings::change(&path, |s| s.only_games = true);
        let place = Place { x: 5, y: 6, right: true };
        assert_eq!(Settings::change(&path, |s| s.place = Some(place)), Settings { only_games: true, place: Some(place), ..Default::default() });
        fs::write(&path, r#"{"size":9000,"transparency":700}"#).unwrap();
        let s = Settings::load(&path);
        assert_eq!((s.size, s.transparency), (300, 100));
        fs::write(&path, "{").unwrap();
        assert_eq!(Settings::load(&path), Settings::default());
        fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    #[test]
    fn games_are_told_from_other_programs() {
        let library = [Game { path: r"D:\Games\Quest".into(), ..Default::default() }];
        let front = |exe: &str, whole_screen| Front { process: 1, exe: exe.into(), whole_screen };
        assert!(front(r"D:\Games\Quest\bin\quest.exe", false).is_game(&library));
        assert!(front(r"D:\Other\race.exe", true).is_game(&library));
        assert!(!front(r"D:\Other\race.exe", false).is_game(&library));
        assert!(!front(r"C:\Program Files\Google\Chrome.exe", true).is_game(&library));
        assert!(!front("", true).is_game(&library));
    }

    #[test]
    fn the_monitor_stays_on_its_screen() {
        let screen = [-1920, 0, 0, 1080];
        assert_eq!(keep_inside([-50, 1070], [300, 60], screen), [-300, 1020]);
        assert_eq!(keep_inside([-3000, -5], [300, 60], screen), [-1920, 0]);
        assert_eq!(keep_inside([-1000, 5], [4000, 60], screen), [-1920, 5], "too wide starts at the left");
    }
}
