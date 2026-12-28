//! The built-in screen: which GPU runs it, and its refresh rate.
use crate::Result;
use std::{mem, ptr, sync::Mutex};
use windows_sys::Win32::{Devices::Display::*, Foundation::ERROR_SUCCESS, Graphics::Gdi::*};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Panel {
    pub device: String,
    pub width: u32,
    pub height: u32,
    pub hz: u32,
    pub rates: Vec<u32>,
    pub adapter: String,
}

fn text(wide: &[u16]) -> String {
    String::from_utf16_lossy(&wide[..wide.iter().position(|c| *c == 0).unwrap_or(wide.len())])
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn is_built_in(tech: DISPLAYCONFIG_VIDEO_OUTPUT_TECHNOLOGY) -> bool {
    [
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_UDI_EMBEDDED,
        DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS,
    ]
    .contains(&tech)
}

fn active_paths() -> Option<Vec<DISPLAYCONFIG_PATH_INFO>> {
    unsafe {
        let (mut paths_n, mut modes_n) = (0, 0);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths_n, &mut modes_n) != ERROR_SUCCESS {
            return None;
        }
        let mut paths: Vec<DISPLAYCONFIG_PATH_INFO> = vec![mem::zeroed(); paths_n as usize];
        let mut modes: Vec<DISPLAYCONFIG_MODE_INFO> = vec![mem::zeroed(); modes_n as usize];
        if QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut paths_n,
            paths.as_mut_ptr(),
            &mut modes_n,
            modes.as_mut_ptr(),
            ptr::null_mut(),
        ) != ERROR_SUCCESS
        {
            return None;
        }
        paths.truncate(paths_n as usize);
        Some(paths)
    }
}

/// Whether a monitor or TV is in use.
pub fn external_screen() -> bool {
    active_paths().is_some_and(|paths| paths.iter().any(|p| !is_built_in(p.targetInfo.outputTechnology)))
}

/// The Windows name (`\\.\DISPLAY1`) of the active built-in screen.
fn built_in_name() -> Option<String> {
    unsafe {
        let paths = active_paths()?;
        let path = paths.iter().find(|p| is_built_in(p.targetInfo.outputTechnology))?;
        let mut name: DISPLAYCONFIG_SOURCE_DEVICE_NAME = mem::zeroed();
        name.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
        name.header.size = mem::size_of_val(&name) as u32;
        name.header.adapterId = path.sourceInfo.adapterId;
        name.header.id = path.sourceInfo.id;
        (DisplayConfigGetDeviceInfo(&mut name.header) == 0).then(|| text(&name.viewGdiDeviceName))
    }
}

fn adapter_name(device: &str) -> Option<String> {
    unsafe {
        for i in 0.. {
            let mut d: DISPLAY_DEVICEW = mem::zeroed();
            d.cb = mem::size_of_val(&d) as u32;
            if EnumDisplayDevicesW(ptr::null(), i, &mut d, 0) == 0 {
                return None;
            }
            if text(&d.DeviceName) == device {
                return Some(text(&d.DeviceString));
            }
        }
        None
    }
}

fn mode(device: &[u16], index: u32) -> Option<DEVMODEW> {
    unsafe {
        let mut m: DEVMODEW = mem::zeroed();
        m.dmSize = mem::size_of_val(&m) as u16;
        (EnumDisplaySettingsW(device.as_ptr(), index, &mut m) != 0).then_some(m)
    }
}

pub fn panel() -> Option<Panel> {
    /// Listing all modes takes the graphics driver long enough to be felt, so it is done once for each screen, chip and size.
    static LAST: Mutex<Option<Panel>> = Mutex::new(None);
    let device = built_in_name()?;
    let w = wide(&device);
    let now = mode(&w, ENUM_CURRENT_SETTINGS)?;
    let adapter = adapter_name(&device).unwrap_or_default();
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(p) = &mut *last
        && (&p.device, &p.adapter, p.width, p.height) == (&device, &adapter, now.dmPelsWidth, now.dmPelsHeight)
        && p.rates.contains(&now.dmDisplayFrequency)
    {
        p.hz = now.dmDisplayFrequency;
        return Some(p.clone());
    }
    let mut rates: Vec<u32> = (0..)
        .map_while(|i| mode(&w, i))
        .filter(|m| m.dmPelsWidth == now.dmPelsWidth && m.dmPelsHeight == now.dmPelsHeight)
        .map(|m| m.dmDisplayFrequency)
        .collect();
    rates.sort_unstable();
    rates.dedup();
    *last = Some(Panel {
        adapter,
        width: now.dmPelsWidth,
        height: now.dmPelsHeight,
        hz: now.dmDisplayFrequency,
        rates,
        device,
    });
    last.clone()
}

/// Whether the built-in screen runs on the dedicated GPU. `None` if Windows cannot say.
pub fn panel_on_dedicated() -> Option<bool> {
    let adapter = panel()?.adapter;
    (!adapter.is_empty()).then(|| crate::gpu::is_dedicated(&adapter))
}

pub fn set_refresh_rate(hz: u32) -> Result<()> {
    let panel = panel().ok_or("The built-in screen is not active.")?;
    if !panel.rates.contains(&hz) {
        return Err(format!("The screen does not support {hz} Hz at this resolution."));
    }
    let w = wide(&panel.device);
    let mut m = mode(&w, ENUM_CURRENT_SETTINGS).ok_or("Windows did not report the current screen settings.")?;
    m.dmDisplayFrequency = hz;
    m.dmFields = DM_DISPLAYFREQUENCY | DM_PELSWIDTH | DM_PELSHEIGHT;
    unsafe {
        if ChangeDisplaySettingsExW(w.as_ptr(), &m, ptr::null_mut(), CDS_TEST, ptr::null()) != DISP_CHANGE_SUCCESSFUL {
            return Err(format!("Windows refused {hz} Hz for this screen."));
        }
        match ChangeDisplaySettingsExW(w.as_ptr(), &m, ptr::null_mut(), CDS_UPDATEREGISTRY, ptr::null()) {
            DISP_CHANGE_SUCCESSFUL => Ok(()),
            code => Err(format!("Windows could not switch to {hz} Hz (code {code}).")),
        }
    }
}
/// Average colors of four vertical strips of the main screen, for the ambient light effect.
pub fn screen_colors() -> [[u8; 3]; 4] {
    let mut out = [[0; 3]; 4];
    unsafe {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
        let screen = GetDC(ptr::null_mut());
        let memory = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, 16, 9);
        let old = SelectObject(memory, bitmap);
        SetStretchBltMode(memory, HALFTONE);
        StretchBlt(memory, 0, 0, 16, 9, screen, 0, 0, GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN), SRCCOPY);
        for (strip, color) in out.iter_mut().enumerate() {
            let mut sum = [0u32; 3];
            for x in 0..4 {
                for y in 0..9 {
                    let c = GetPixel(memory, strip as i32 * 4 + x, y);
                    (0..3).for_each(|i| sum[i] += c >> (8 * i) & 0xFF);
                }
            }
            *color = sum.map(|s| (s / 36) as u8);
        }
        SelectObject(memory, old);
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(ptr::null_mut(), screen);
    }
    out
}

