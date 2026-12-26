//! Minimal access to ASUS HID devices.
//!
//! General HID libraries open and query every device on the PC while listing them, and some
//! devices never answer. This only touches interfaces whose path carries ASUS's vendor ID.
use crate::Result;
use std::{ffi::c_void, mem, ptr};
use windows_sys::Win32::{
    Devices::{
        DeviceAndDriverInstallation::{CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CM_Get_Device_Interface_ListW, CM_Get_Device_Interface_List_SizeW},
        HumanInterfaceDevice::{
            HIDP_BUTTON_CAPS, HIDP_CAPS, HIDP_VALUE_CAPS, HidD_FreePreparsedData, HidD_GetFeature, HidD_GetHidGuid, HidD_GetPreparsedData, HidD_GetProductString, HidD_SetFeature,
            HidD_SetOutputReport, HidP_Feature, HidP_GetButtonCaps, HidP_GetCaps, HidP_GetValueCaps, PHIDP_PREPARSED_DATA,
        },
    },
    Foundation::{CloseHandle, ERROR_IO_PENDING, GENERIC_READ, GENERIC_WRITE, GetLastError, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0},
    Storage::FileSystem::{CreateFileW, FILE_FLAG_OVERLAPPED, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING, ReadFile, WriteFile},
    System::{IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED}, Threading::{CreateEventW, WaitForSingleObject}},
};

#[derive(Clone, Debug, PartialEq)]
pub struct Info {
    pub path: String,
    pub name: String,
    pub product: u16,
    pub usage_page: u16,
    pub usage: u16,
    pub input_len: usize,
    pub output_len: usize,
    pub feature_len: usize,
    /// Numbers of the feature reports it has.
    pub reports: Vec<u8>,
}

struct Owned(HANDLE);
impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

fn open_path(path: &str, access: u32, flags: u32) -> Option<Owned> {
    let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
    let handle = unsafe {
        CreateFileW(wide.as_ptr(), access, FILE_SHARE_READ | FILE_SHARE_WRITE, ptr::null(), OPEN_EXISTING, flags, ptr::null_mut())
    };
    (handle != INVALID_HANDLE_VALUE).then_some(Owned(handle))
}

/// The four hex digits after `key` in a device path.
fn hex_after(path: &str, key: &str) -> Option<u16> {
    let at = path.to_ascii_lowercase().find(key)? + key.len();
    u16::from_str_radix(path.get(at..at + 4)?, 16).ok()
}

fn describe(path: &str) -> Option<Info> {
    // No read or write access is needed to ask what a device is.
    let handle = open_path(path, 0, 0)?;
    unsafe {
        let mut data: PHIDP_PREPARSED_DATA = mem::zeroed();
        if !HidD_GetPreparsedData(handle.0, &mut data) {
            return None;
        }
        let mut name = [0u16; 126];
        HidD_GetProductString(handle.0, name.as_mut_ptr() as *mut c_void, 252);
        let end = name.iter().position(|c| *c == 0).unwrap_or(126);
        let mut caps: HIDP_CAPS = mem::zeroed();
        HidP_GetCaps(data, &mut caps);
        let mut reports = vec![];
        if caps.NumberFeatureValueCaps > 0 {
            let mut count = caps.NumberFeatureValueCaps;
            let mut values: Vec<HIDP_VALUE_CAPS> = vec![mem::zeroed(); count as usize];
            HidP_GetValueCaps(HidP_Feature, values.as_mut_ptr(), &mut count, data);
            reports.extend(values.iter().take(count as usize).map(|v| v.ReportID));
        }
        if caps.NumberFeatureButtonCaps > 0 {
            let mut count = caps.NumberFeatureButtonCaps;
            let mut buttons: Vec<HIDP_BUTTON_CAPS> = vec![mem::zeroed(); count as usize];
            HidP_GetButtonCaps(HidP_Feature, buttons.as_mut_ptr(), &mut count, data);
            reports.extend(buttons.iter().take(count as usize).map(|b| b.ReportID));
        }
        reports.sort_unstable();
        reports.dedup();
        HidD_FreePreparsedData(data);
        Some(Info {
            reports,
            path: path.into(),
            name: String::from_utf16_lossy(&name[..end]),
            product: hex_after(path, "pid_")?,
            usage_page: caps.UsagePage,
            usage: caps.Usage,
            input_len: caps.InputReportByteLength as usize,
            output_len: caps.OutputReportByteLength as usize,
            feature_len: caps.FeatureReportByteLength as usize,
        })
    }
}

/// ASUS HID interfaces that are plugged in.
pub fn asus_devices() -> Vec<Info> {
    unsafe {
        let mut guid = mem::zeroed();
        HidD_GetHidGuid(&mut guid);
        let mut len = 0;
        if CM_Get_Device_Interface_List_SizeW(&mut len, &guid, ptr::null(), CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != 0 {
            return vec![];
        }
        let mut list = vec![0u16; len as usize];
        if CM_Get_Device_Interface_ListW(&guid, ptr::null(), list.as_mut_ptr(), len, CM_GET_DEVICE_INTERFACE_LIST_PRESENT) != 0 {
            return vec![];
        }
        String::from_utf16_lossy(&list)
            .split('\0')
            .filter(|p| hex_after(p, "vid_") == Some(0x0B05))
            .filter_map(describe)
            .collect()
    }
}

pub struct Device {
    handle: Owned,
    pub info: Info,
}
unsafe impl Send for Device {}

impl Device {
    pub fn open(info: &Info) -> Result<Self> {
        let handle = open_path(&info.path, GENERIC_READ | GENERIC_WRITE, FILE_FLAG_OVERLAPPED)
            .ok_or_else(|| format!("The keyboard could not be opened (Windows error {}).", unsafe { GetLastError() }))?;
        Ok(Self { handle, info: info.clone() })
    }

    fn padded(packet: &[u8], len: usize) -> Vec<u8> {
        let mut report = packet.to_vec();
        report.resize(len.max(packet.len()), 0);
        report
    }

    pub fn set_feature(&self, packet: &[u8]) -> Result<()> {
        let report = Self::padded(packet, self.info.feature_len);
        let ok = unsafe { HidD_SetFeature(self.handle.0, report.as_ptr() as *const c_void, report.len() as u32) };
        if ok { Ok(()) } else { Err(format!("The keyboard did not accept the change (Windows error {}).", unsafe { GetLastError() })) }
    }

    pub fn get_feature(&self, report_id: u8) -> Result<Vec<u8>> {
        let mut report = Self::padded(&[report_id], self.info.feature_len);
        let ok = unsafe { HidD_GetFeature(self.handle.0, report.as_mut_ptr() as *mut c_void, report.len() as u32) };
        if ok { Ok(report) } else { Err(format!("The device did not answer (Windows error {}).", unsafe { GetLastError() })) }
    }

    /// Sends an output report, the way ASUS's own apps talk to the keyboard.
    pub fn write(&self, packet: &[u8]) -> Result<()> {
        let report = Self::padded(packet, self.info.output_len);
        let failed = || Err(format!("The keyboard did not accept the change (Windows error {}).", unsafe { GetLastError() }));
        unsafe {
            let event = CreateEventW(ptr::null(), 1, 0, ptr::null());
            if event.is_null() {
                return Err("Windows could not create an event.".into());
            }
            let event = Owned(event);
            let mut pending: OVERLAPPED = mem::zeroed();
            pending.hEvent = event.0;
            let mut n = 0;
            if WriteFile(self.handle.0, report.as_ptr(), report.len() as u32, ptr::null_mut(), &mut pending) == 0 {
                if GetLastError() != ERROR_IO_PENDING {
                    return failed();
                }
                if WaitForSingleObject(event.0, 1000) != WAIT_OBJECT_0 {
                    CancelIoEx(self.handle.0, &pending);
                }
            }
            if GetOverlappedResult(self.handle.0, &pending, &mut n, 1) == 0 { failed() } else { Ok(()) }
        }
    }

    pub fn set_output(&self, packet: &[u8]) -> Result<()> {
        let report = Self::padded(packet, self.info.output_len);
        let ok = unsafe { HidD_SetOutputReport(self.handle.0, report.as_ptr() as *const c_void, report.len() as u32) };
        if ok { Ok(()) } else { Err(format!("The device did not accept the change (Windows error {}).", unsafe { GetLastError() })) }
    }

    /// Waits up to `ms` for an input report. Returns an empty report on timeout.
    pub fn read(&self, ms: u32) -> Result<Vec<u8>> {
        let mut report = vec![0u8; self.info.input_len.max(1)];
        unsafe {
            let event = CreateEventW(ptr::null(), 1, 0, ptr::null());
            if event.is_null() {
                return Err("Windows could not create an event.".into());
            }
            let event = Owned(event);
            let mut pending: OVERLAPPED = mem::zeroed();
            pending.hEvent = event.0;
            let mut n = 0;
            if ReadFile(self.handle.0, report.as_mut_ptr(), report.len() as u32, ptr::null_mut(), &mut pending) == 0 {
                if GetLastError() != ERROR_IO_PENDING {
                    return Err("The keyboard was disconnected.".into());
                }
                if WaitForSingleObject(event.0, ms) != WAIT_OBJECT_0 {
                    CancelIoEx(self.handle.0, &pending);
                }
            }
            // Also waits for a cancelled read, so Windows is done with `report` and `pending`.
            if GetOverlappedResult(self.handle.0, &pending, &mut n, 1) == 0 {
                n = 0;
            }
            report.truncate(n as usize);
        }
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_ids_from_a_device_path() {
        let path = r"\\?\HID#VID_0B05&PID_19B6&MI_00&Col04#8&3a#{4d1e55b2}";
        assert_eq!(hex_after(path, "vid_"), Some(0x0B05));
        assert_eq!(hex_after(path, "pid_"), Some(0x19B6));
        assert_eq!(hex_after("vid_0", "vid_"), None);
    }
}
