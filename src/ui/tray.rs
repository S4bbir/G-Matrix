//! Keeps GMatrix running next to the clock. A window exists only while it is open, because the
//! graphics driver behind it needs several times more memory than the rest of GMatrix.
use super::{App, Page, device, new_version::NewVersion, updates::Center};
use eframe::egui::{Context, Pos2, Vec2, ViewportBuilder, ViewportInfo, pos2};
use gmatrix::{
    service::{Command, Handle},
    system::{Call, Calls},
};
use std::{
    ptr,
    sync::{Arc, Mutex, MutexGuard, atomic::{AtomicBool, Ordering::Relaxed}},
    thread,
    time::Duration,
};
use tray_icon::{
    MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};
use windows_sys::Win32::{
    Foundation::POINT,
    Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromPoint},
    System::Threading::{GetCurrentProcess, GetCurrentThreadId, INFINITE, SetProcessWorkingSetSize},
    UI::WindowsAndMessaging::{
        DispatchMessageW, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW, PostThreadMessageW, QS_ALLINPUT, TranslateMessage, WM_NULL,
    },
};

pub static QUIT: AtomicBool = AtomicBool::new(false);

/// What the next window takes over from the last one.
pub struct Kept {
    pub start: (Page, device::Tab),
    pub narrow: bool,
    pub newer: NewVersion,
    pub center: Center,
    pub place: Option<Place>,
    pub seen_message: u64,
    /// GMatrix ends when the window closes.
    pub quit: bool,
}

#[derive(Clone, Copy)]
pub struct Place {
    corner: Pos2,
    size: Vec2,
    /// Pixels in a point.
    scale: f32,
    maximized: bool,
}
impl Place {
    /// Where the window is now. A maximized or minimized one keeps the place it had before.
    pub fn follow(last: Option<Place>, now: &ViewportInfo) -> Option<Place> {
        let (Some(outer), Some(inner)) = (now.outer_rect, now.inner_rect) else { return last };
        if now.minimized == Some(true) || inner.width() < 1.0 {
            return last;
        }
        if now.maximized == Some(true) {
            return last.map(|p| Place { maximized: true, ..p });
        }
        Some(Place { corner: outer.min, size: inner.size(), scale: now.native_pixels_per_point.unwrap_or(1.0), maximized: false })
    }
    fn apply(self, window: ViewportBuilder) -> ViewportBuilder {
        // The screen it was on may be gone.
        let title = pos2(self.corner.x + self.size.x / 2.0, self.corner.y + 15.0) * self.scale;
        let there = unsafe { !MonitorFromPoint(POINT { x: title.x as i32, y: title.y as i32 }, MONITOR_DEFAULTTONULL).is_null() };
        let window = window.with_inner_size(self.size).with_maximized(self.maximized);
        if there { window.with_position(self.corner) } else { window }
    }
}

pub fn lock<T>(of: &Mutex<T>) -> MutexGuard<'_, T> {
    of.lock().unwrap_or_else(|e| e.into_inner())
}

/// The window that is open, if any.
#[derive(Clone)]
struct Screen {
    open: Arc<Mutex<Option<Context>>>,
    thread: u32,
}
impl Screen {
    /// Draws again, if there is a window.
    fn repaint(&self) {
        if let Some(ctx) = &*lock(&self.open) {
            ctx.request_repaint();
        }
    }
    /// Makes the window, or the wait for one, look at what was asked.
    fn wake(&self) {
        self.repaint();
        unsafe { PostThreadMessageW(self.thread, WM_NULL, 0, 0) };
    }
}

pub fn run(window: ViewportBuilder, read_only: bool, calls: Option<Calls>, hidden: bool, start: (Page, device::Tab)) -> eframe::Result {
    let screen = Screen { open: Arc::default(), thread: unsafe { GetCurrentThreadId() } };
    let (now, newer) = (screen.clone(), NewVersion::default());
    // The laptop's ROG key asks for the window through this, so it has to end the wait, too.
    let service = gmatrix::service::start(read_only, move || now.wake());
    let tray = build(&service, &screen);
    if let Some(calls) = calls {
        let (service, screen) = (service.clone(), screen.clone());
        thread::spawn(move || {
            while let Some(call) = calls.next() {
                match call {
                    Call::Open => service.request_open(),
                    Call::Quit => QUIT.store(true, Relaxed),
                }
                screen.wake();
            }
        });
    }
    if !read_only {
        let now = screen.clone();
        newer.watch(service.clone(), move || now.repaint());
    }
    let kept = Arc::new(Mutex::new(Kept { start, narrow: false, newer, center: Center::default(), place: None, seen_message: 0, quit: false }));
    let mut hidden = hidden && tray.is_some();
    let result = loop {
        service.set_visible(!hidden);
        if hidden && !wait(&service, &kept) {
            break Ok(());
        }
        service.set_visible(true);
        let place = lock(&kept).place;
        let options = eframe::NativeOptions {
            viewport: place.map_or(window.clone(), |p| p.apply(window.clone())),
            run_and_return: true,
            ..Default::default()
        };
        // Without a tray icon there would be no way back to a closed window.
        lock(&kept).quit = tray.is_none();
        let (service, screen, kept_too, has_tray) = (service.clone(), screen.clone(), kept.clone(), tray.is_some());
        let open = screen.open.clone();
        let result = eframe::run_native("GMatrix", options, Box::new(move |cc| {
            *lock(&screen.open) = Some(cc.egui_ctx.clone());
            Ok(Box::new(App::new(cc, service, kept_too, has_tray)))
        }));
        *lock(&open) = None;
        if result.is_err() || lock(&kept).quit {
            break result;
        }
        hidden = true;
    };
    service.send(Command::Quit);
    // Lets the service close the monitor window first.
    thread::sleep(Duration::from_millis(600));
    result
}

/// Waits next to the clock until the window is wanted. Returns false when GMatrix should end.
fn wait(service: &Handle, kept: &Mutex<Kept>) -> bool {
    // Hands back what the window has left behind. What is still needed comes back by itself.
    unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
    loop {
        if QUIT.load(Relaxed) || lock(kept).newer.is_ready() {
            return false;
        }
        if service.take_open_request() {
            return true;
        }
        let limit = if lock(kept).newer.is_installing() { 500 } else { INFINITE };
        unsafe {
            MsgWaitForMultipleObjectsEx(0, ptr::null(), limit, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            let mut message: MSG = std::mem::zeroed();
            while PeekMessageW(&mut message, ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    }
}

fn build(service: &Handle, screen: &Screen) -> Option<TrayIcon> {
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

    let (handle, wake) = (service.clone(), screen.clone());
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        match event.id.0.as_str() {
            "open" => handle.request_open(),
            "quit" => QUIT.store(true, Relaxed),
            "overlay" => handle.send(Command::SetOverlay(!handle.snapshot().overlay)),
            id => {
                if let Ok(id) = id.parse() {
                    handle.send(Command::SetMode(id));
                }
            }
        }
        wake.wake();
    })));
    let (handle, wake) = (service.clone(), screen.clone());
    TrayIconEvent::set_event_handler(Some(move |event: TrayIconEvent| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
            handle.request_open();
            wake.wake();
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

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{Rect, vec2};

    #[test]
    fn the_window_comes_back_where_it_was() {
        let rect = |x, y, w, h| Some(Rect::from_min_size(pos2(x, y), vec2(w, h)));
        let mut now = ViewportInfo { outer_rect: rect(50.0, 60.0, 1010.0, 640.0), inner_rect: rect(55.0, 90.0, 1000.0, 600.0), ..Default::default() };
        let place = Place::follow(None, &now);
        now.maximized = Some(true);
        (now.outer_rect, now.inner_rect) = (rect(0.0, 0.0, 1920.0, 1200.0), rect(0.0, 30.0, 1920.0, 1170.0));
        let large = Place::follow(place, &now).unwrap();
        assert!(large.maximized && large.corner == pos2(50.0, 60.0) && large.size == vec2(1000.0, 600.0));
        now.minimized = Some(true);
        assert!(Place::follow(Some(large), &now).unwrap().maximized);
        // Far outside every screen.
        let lost = Place { corner: pos2(90_000.0, 0.0), ..large }.apply(ViewportBuilder::default());
        assert!(lost.position.is_none() && lost.inner_size == Some(vec2(1000.0, 600.0)));
    }
}
