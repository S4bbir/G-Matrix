//! Client for the ASUS System Control Interface driver (`\\.\ATKACPI`).
//!
//! The driver forwards a method name and arguments to the laptop's firmware:
//! `DSTS` reads a device's status and `DEVS` sets it. See docs/FINDINGS.md.
use crate::Result;
use std::{ffi::c_void, ptr};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, GetLastError, HANDLE, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING},
    System::IO::DeviceIoControl,
};

const IOCTL_ACPI_METHOD: u32 = 0x0022_240C;
const PRESENT: u32 = 0x0001_0000;

/// Firmware device identifiers.
pub mod id {
    pub const PERFORMANCE_MODE: u32 = 0x0012_0075;
    pub const GPU_ECO: u32 = 0x0009_0020;
    pub const GPU_MUX: u32 = 0x0009_0016;
    pub const CHARGE_LIMIT: u32 = 0x0012_0057;
    pub const PANEL_OVERDRIVE: u32 = 0x0005_0019;
    pub const BOOT_SOUND: u32 = 0x0013_0022;
    pub const FN_LOCK: u32 = 0x0010_0023;
    /// Processor power limits in watts: sustained, two-minute and ten-second.
    pub const CPU_SUSTAINED: u32 = 0x0012_00A3;
    pub const CPU_SLOW: u32 = 0x0012_00A0;
    pub const CPU_FAST: u32 = 0x0012_00C1;
    pub const GPU_BOOST: u32 = 0x0012_00C0;
    pub const GPU_TEMP_TARGET: u32 = 0x0012_00C2;
    pub const CPU_TEMP: u32 = 0x0012_0094;
    pub const CPU_FAN: u32 = 0x0011_0013;
    pub const GPU_FAN: u32 = 0x0011_0014;
    pub const MID_FAN: u32 = 0x0011_0031;
    pub const CPU_CURVE: u32 = 0x0011_0024;
    pub const GPU_CURVE: u32 = 0x0011_0025;
    pub const MID_CURVE: u32 = 0x0011_0032;
}

pub trait Acpi: Send {
    fn read(&self, device: u32, arg: u32) -> Result<[u8; 16]>;
    fn write(&self, device: u32, payload: &[u8]) -> Result<()>;

    /// The value of a device, or `None` when this laptop does not have it.
    fn value(&self, device: u32) -> Option<u16> {
        let raw = self.read(device, 0).ok()?;
        decode_status(u32::from_le_bytes(raw[..4].try_into().unwrap()))
    }
    fn set(&self, device: u32, value: u32) -> Result<()> {
        self.write(device, &value.to_le_bytes())
    }
}

pub fn decode_status(raw: u32) -> Option<u16> {
    (raw & PRESENT != 0).then_some(raw as u16)
}

pub fn encode(method: &[u8; 4], device: u32, payload: &[u8]) -> Vec<u8> {
    let mut packet = Vec::with_capacity(12 + payload.len());
    packet.extend_from_slice(method);
    packet.extend_from_slice(&(4 + payload.len() as u32).to_le_bytes());
    packet.extend_from_slice(&device.to_le_bytes());
    packet.extend_from_slice(payload);
    packet
}

pub struct Driver(HANDLE);
// The handle is only used through DeviceIoControl, which is thread safe.
unsafe impl Send for Driver {}

impl Driver {
    pub fn open() -> Result<Self> {
        let path: Vec<u16> = r"\\.\ATKACPI".encode_utf16().chain([0]).collect();
        let handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                ptr::null(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                ptr::null_mut(),
            )
        };
        if handle == INVALID_HANDLE_VALUE {
            return Err(format!(
                "The ASUS System Control Interface driver is not available (Windows error {}).",
                unsafe { GetLastError() }
            ));
        }
        Ok(Self(handle))
    }

    fn call(&self, packet: &[u8]) -> Result<[u8; 16]> {
        let mut out = [0u8; 16];
        let mut returned = 0u32;
        let ok = unsafe {
            DeviceIoControl(
                self.0,
                IOCTL_ACPI_METHOD,
                packet.as_ptr() as *const c_void,
                packet.len() as u32,
                out.as_mut_ptr() as *mut c_void,
                out.len() as u32,
                &mut returned,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            return Err(format!("The laptop firmware rejected the request (Windows error {}).", unsafe { GetLastError() }));
        }
        Ok(out)
    }
}

impl Drop for Driver {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

impl Acpi for Driver {
    fn read(&self, device: u32, arg: u32) -> Result<[u8; 16]> {
        self.call(&encode(b"DSTS", device, &arg.to_le_bytes()))
    }
    fn write(&self, device: u32, payload: &[u8]) -> Result<()> {
        let out = self.call(&encode(b"DEVS", device, payload))?;
        match u32::from_le_bytes(out[..4].try_into().unwrap()) {
            1 => Ok(()),
            code => Err(format!("The laptop firmware did not accept the change (code {code}).")),
        }
    }
}

/// Stands in for the driver in read-only mode: reads pass through, writes never reach the laptop.
pub struct ReadOnly<T: Acpi>(pub T);
impl<T: Acpi> Acpi for ReadOnly<T> {
    fn read(&self, device: u32, arg: u32) -> Result<[u8; 16]> {
        self.0.read(device, arg)
    }
    fn write(&self, _: u32, _: &[u8]) -> Result<()> {
        Err("Read-only mode is on, so nothing was changed.".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packet_layout_matches_the_driver() {
        assert_eq!(
            encode(b"DSTS", id::PERFORMANCE_MODE, &0u32.to_le_bytes()),
            [b'D', b'S', b'T', b'S', 8, 0, 0, 0, 0x75, 0, 0x12, 0, 0, 0, 0, 0]
        );
        assert_eq!(encode(b"DEVS", id::CPU_CURVE, &[7; 16])[4], 20);
    }

    #[test]
    fn absent_devices_have_no_value() {
        assert_eq!(decode_status(0x0001_001F), Some(31));
        assert_eq!(decode_status(0), None);
    }
}
