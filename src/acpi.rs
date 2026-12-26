//! Client for the ASUS System Control Interface driver (`\\.\ATKACPI`).
//!
//! The driver forwards a method name and arguments to the laptop's firmware:
//! `DSTS` reads a device's status and `DEVS` sets it. See docs/FINDINGS.md.
use crate::{Result, laptop::Laptop};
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
    /// The same three on Zenbook, Vivobook, ExpertBook and ProArt. `Fitted` picks the right ones.
    pub const OFFICE_MODE: u32 = 0x0011_0019;
    pub const OFFICE_GPU_ECO: u32 = 0x0009_0120;
    pub const OFFICE_GPU_MUX: u32 = 0x0009_0026;
    pub const CHARGE_LIMIT: u32 = 0x0012_0057;
    pub const PANEL_OVERDRIVE: u32 = 0x0005_0019;
    pub const BOOT_SOUND: u32 = 0x0013_0022;
    pub const FN_LOCK: u32 = 0x0010_0023;
    /// Processor power limits in watts: sustained, two-minute and ten-second.
    pub const CPU_SUSTAINED: u32 = 0x0012_00A3;
    pub const CPU_SLOW: u32 = 0x0012_00A0;
    pub const CPU_FAST: u32 = 0x0012_00C1;
    /// The processor's own limit on laptops with only AMD parts.
    pub const CPU_ONLY: u32 = 0x0012_00B0;
    pub const GPU_BOOST: u32 = 0x0012_00C0;
    pub const GPU_TEMP_TARGET: u32 = 0x0012_00C2;
    pub const CPU_TEMP: u32 = 0x0012_0094;
    pub const GPU_TEMP: u32 = 0x0012_0097;
    pub const CPU_FAN: u32 = 0x0011_0013;
    pub const GPU_FAN: u32 = 0x0011_0014;
    pub const MID_FAN: u32 = 0x0011_0031;
    /// Lowest and highest fan power, on models that take no curve.
    pub const CPU_RANGE: u32 = 0x0011_0022;
    pub const GPU_RANGE: u32 = 0x0011_0023;
    pub const CPU_CURVE: u32 = 0x0011_0024;
    pub const GPU_CURVE: u32 = 0x0011_0025;
    pub const MID_CURVE: u32 = 0x0011_0032;
    /// Keyboard light, on models that light it through the firmware.
    pub const LIGHT_LEVEL: u32 = 0x0005_0021;
    pub const LIGHT_COLOR: u32 = 0x0010_0056;
    pub const LIGHT_COLOR_2: u32 = 0x0010_005A;
    pub const LIGHT_STATES: u32 = 0x0010_0057;

    /// The panel dims itself to save power: 0 off, 1 on.
    pub const OPTIMAL_BRIGHTNESS: u32 = 0x0005_002A;
    /// Bit 0: the round plug, bit 1: USB-C.
    pub const CHARGER: u32 = 0x0012_006C;
    /// Memory for the processor's own graphics: an older list of fixed sizes, and one the firmware tells.
    pub const GRAPHICS_MEMORY_OLD: u32 = 0x0006_00C1;
    pub const GRAPHICS_MEMORY: u32 = 0x0006_00C4;

    pub const ALL: [(&str, u32); 38] = [
        ("Operating mode", PERFORMANCE_MODE), ("Operating mode (office)", OFFICE_MODE),
        ("GPU eco", GPU_ECO), ("GPU eco (office)", OFFICE_GPU_ECO), ("GPU switch", GPU_MUX), ("GPU switch (office)", OFFICE_GPU_MUX),
        ("Charge limit", CHARGE_LIMIT), ("Panel overdrive", PANEL_OVERDRIVE), ("Start-up sound", BOOT_SOUND), ("Fn lock", FN_LOCK),
        ("CPU sustained power", CPU_SUSTAINED), ("CPU slow power", CPU_SLOW), ("CPU fast power", CPU_FAST), ("CPU-only power", CPU_ONLY),
        ("GPU boost", GPU_BOOST), ("GPU temperature target", GPU_TEMP_TARGET), ("CPU temperature", CPU_TEMP), ("GPU temperature", GPU_TEMP),
        ("CPU fan", CPU_FAN), ("GPU fan", GPU_FAN), ("Middle fan", MID_FAN), ("CPU fan range", CPU_RANGE), ("GPU fan range", GPU_RANGE),
        ("CPU fan curve", CPU_CURVE), ("GPU fan curve", GPU_CURVE), ("Middle fan curve", MID_CURVE),
        ("Light level", LIGHT_LEVEL), ("Light color", LIGHT_COLOR), ("Light color 2", LIGHT_COLOR_2), ("Light states", LIGHT_STATES),
        ("Backlight set-up", 0x0005_002F), ("Overdrive support", 0x0005_0020), ("XG Mobile", 0x0009_0018), ("Screen connection", 0x0009_0030),
        ("Optimal brightness", OPTIMAL_BRIGHTNESS), ("Charger", CHARGER), ("Graphics memory (old)", GRAPHICS_MEMORY_OLD), ("Graphics memory", GRAPHICS_MEMORY),
    ];
}

pub trait Acpi: Send {
    fn read(&self, device: u32, arg: u32) -> Result<[u8; 16]>;
    fn write(&self, device: u32, payload: &[u8]) -> Result<()>;
    /// The few devices that answer with a list.
    fn read_long(&self, _device: u32) -> Result<[u8; 64]> {
        Err("This laptop gives no long answers.".into())
    }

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

    fn call<const N: usize>(&self, packet: &[u8]) -> Result<[u8; N]> {
        let mut out = [0u8; N];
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

impl Driver {
    /// Tells the firmware that an app is listening. Some models send no special keys before this.
    pub fn greet(&self) {
        let _ = self.call::<16>(b"INIT\x08\0\0\0\0\0\0\0\0\0\0\0");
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
    fn read_long(&self, device: u32) -> Result<[u8; 64]> {
        self.call(&encode(b"DSTS", device, &[0; 8]))
    }
    fn write(&self, device: u32, payload: &[u8]) -> Result<()> {
        let out: [u8; 16] = self.call(&encode(b"DEVS", device, payload))?;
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
    fn read_long(&self, device: u32) -> Result<[u8; 64]> {
        self.0.read_long(device)
    }
    fn write(&self, _: u32, _: &[u8]) -> Result<()> {
        Err("Read-only mode is on, so nothing was changed.".into())
    }
}

/// Lets the rest of the app use one set of numbers and meanings on every laptop.
pub struct Fitted<T: Acpi> {
    inner: T,
    laptop: Laptop,
}
impl Fitted<Driver> {
    pub fn open() -> Result<Self> {
        Ok(Self::new(Driver::open()?, Laptop::here()))
    }
}
impl<T: Acpi> Fitted<T> {
    pub fn new(inner: T, laptop: Laptop) -> Self {
        Self { inner, laptop }
    }
    fn number(&self, device: u32) -> u32 {
        match device {
            id::GPU_ECO if self.laptop.office() => id::OFFICE_GPU_ECO,
            id::GPU_MUX if self.laptop.office() => id::OFFICE_GPU_MUX,
            // Most office models lack the usual control, but not all of them.
            id::PERFORMANCE_MODE if self.inner.value(device).is_none() && self.inner.value(id::OFFICE_MODE).is_some() => id::OFFICE_MODE,
            other => other,
        }
    }
    fn send(&self, device: u32, payload: &[u8]) -> Result<()> {
        // Office models count Silent as 1 and the fastest mode as 2.
        let swapped = [match payload[0] { 1 => 2, 2 => 1, v => v }, 0, 0, 0];
        self.inner.write(device, if device == id::OFFICE_MODE { &swapped } else { payload })
    }
}
impl<T: Acpi> Acpi for Fitted<T> {
    fn read(&self, device: u32, arg: u32) -> Result<[u8; 16]> {
        let mut raw = self.inner.read(self.number(device), arg)?;
        if device == id::FN_LOCK && self.laptop.inverted_fn_lock() {
            raw[0] ^= 1;
        }
        Ok(raw)
    }
    fn read_long(&self, device: u32) -> Result<[u8; 64]> {
        self.inner.read_long(device)
    }
    fn write(&self, device: u32, payload: &[u8]) -> Result<()> {
        let number = self.number(device);
        if device == id::FN_LOCK && self.laptop.inverted_fn_lock() {
            return self.inner.write(number, &[payload[0] ^ 1, 0, 0, 0]);
        }
        let result = self.send(number, payload);
        if result.is_err() && number == id::PERFORMANCE_MODE && self.inner.value(number).is_none() {
            return self.send(id::OFFICE_MODE, payload).or(result);
        }
        // Some models answer with another code although they made the change.
        let wanted = <[u8; 4]>::try_from(payload).map(u32::from_le_bytes).ok();
        if result.is_err() && wanted.is_some() && wanted == self.inner.value(number).map(u32::from) {
            return Ok(());
        }
        result
    }
}

/// A pretend laptop for tests.
#[cfg(test)]
pub mod fake {
    use super::*;
    use std::{collections::HashMap, sync::{Arc, Mutex}};

    pub type Writes = Arc<Mutex<Vec<(u32, Vec<u8>)>>>;
    #[derive(Clone, Default)]
    pub struct Fake {
        pub writes: Writes,
        pub values: HashMap<u32, u16>,
        pub curves: HashMap<u32, [u8; 16]>,
        pub long: HashMap<u32, [u8; 64]>,
        pub refuses: Vec<u32>,
    }
    impl Fake {
        pub fn with(values: &[(u32, u16)]) -> Self {
            Self { values: values.iter().copied().collect(), ..Default::default() }
        }
        pub fn written(&self) -> Vec<(u32, Vec<u8>)> {
            self.writes.lock().unwrap().clone()
        }
    }
    impl Acpi for Fake {
        fn read(&self, device: u32, _: u32) -> Result<[u8; 16]> {
            if let Some(curve) = self.curves.get(&device) {
                return Ok(*curve);
            }
            let value = self.values.get(&device).ok_or("absent")?;
            let mut out = [0; 16];
            out[..4].copy_from_slice(&(PRESENT | *value as u32).to_le_bytes());
            Ok(out)
        }
        fn read_long(&self, device: u32) -> Result<[u8; 64]> {
            self.long.get(&device).copied().ok_or("absent".into())
        }
        fn write(&self, device: u32, payload: &[u8]) -> Result<()> {
            if self.refuses.contains(&device) {
                return Err("refused".into());
            }
            self.writes.lock().unwrap().push((device, payload.to_vec()));
            Ok(())
        }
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

    fn fitted(model: &str, values: &[(u32, u16)]) -> (Fitted<fake::Fake>, fake::Writes) {
        let fake = fake::Fake::with(values);
        let writes = fake.writes.clone();
        (Fitted::new(fake, Laptop::new(model, "AMD")), writes)
    }

    #[test]
    fn office_laptops_get_their_own_numbers() {
        let (zenbook, writes) = fitted("ASUS Zenbook 14 UX3405MA", &[(id::OFFICE_MODE, 0), (id::OFFICE_GPU_ECO, 1), (id::GPU_MUX, 0)]);
        assert_eq!((zenbook.value(id::GPU_ECO), zenbook.value(id::GPU_MUX)), (Some(1), None));
        assert!(zenbook.value(id::PERFORMANCE_MODE).is_some());
        for mode in [0, 1, 2] {
            zenbook.set(id::PERFORMANCE_MODE, mode).unwrap();
        }
        zenbook.set(id::GPU_ECO, 0).unwrap();
        let sent: Vec<(u32, u8)> = writes.lock().unwrap().iter().map(|w| (w.0, w.1[0])).collect();
        assert_eq!(sent, [(id::OFFICE_MODE, 0), (id::OFFICE_MODE, 2), (id::OFFICE_MODE, 1), (id::OFFICE_GPU_ECO, 0)]);
    }

    #[test]
    fn a_rog_laptop_is_left_as_it_is() {
        let (strix, writes) = fitted("ROG Strix G16 G614PH", &[(id::PERFORMANCE_MODE, 3), (id::GPU_ECO, 0), (id::OFFICE_MODE, 0), (id::FN_LOCK, 3)]);
        assert_eq!((strix.value(id::GPU_ECO), strix.value(id::FN_LOCK)), (Some(0), Some(3)));
        strix.set(id::PERFORMANCE_MODE, 1).unwrap();
        strix.set(id::FN_LOCK, 1).unwrap();
        assert_eq!(*writes.lock().unwrap(), [(id::PERFORMANCE_MODE, vec![1, 0, 0, 0]), (id::FN_LOCK, vec![1, 0, 0, 0])]);
    }

    #[test]
    fn fn_lock_is_turned_round_on_tuf() {
        let (tuf, writes) = fitted("ASUS TUF Gaming A15 FA507NV", &[(id::FN_LOCK, 2)]);
        assert_eq!(tuf.value(id::FN_LOCK), Some(3));
        tuf.set(id::FN_LOCK, 1).unwrap();
        assert_eq!(writes.lock().unwrap()[0].1, [0, 0, 0, 0]);
    }

    #[test]
    fn a_change_that_was_made_counts_whatever_the_answer() {
        let fake = fake::Fake { refuses: vec![id::PANEL_OVERDRIVE], ..fake::Fake::with(&[(id::PANEL_OVERDRIVE, 1)]) };
        let laptop = Fitted::new(fake, Laptop::default());
        assert!(laptop.set(id::PANEL_OVERDRIVE, 1).is_ok());
        assert!(laptop.set(id::PANEL_OVERDRIVE, 0).is_err());
    }

    #[test]
    fn absent_devices_have_no_value() {
        assert_eq!(decode_status(0x0001_001F), Some(31));
        assert_eq!(decode_status(0), None);
    }
}
