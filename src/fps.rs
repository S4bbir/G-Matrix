//! Frames per second of another program, counted from Windows' own record of presented frames.
//!
//! Windows shows that record only to administrators. A small second copy of GMatrix therefore reads it,
//! after the user approved. The two share four numbers and nothing else, and it ends with GMatrix.
use crate::Result;
use std::{collections::VecDeque, mem, ptr, sync::{Mutex, atomic::{AtomicU32, Ordering}}, thread};
use windows_sys::{
    Win32::{
        Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, HANDLE, INVALID_HANDLE_VALUE, WAIT_TIMEOUT},
        System::{
            Diagnostics::Etw::*,
            Memory::{CreateFileMappingW, FILE_MAP_READ, FILE_MAP_WRITE, MapViewOfFile, OpenFileMappingW, PAGE_READWRITE},
            Performance::{QueryPerformanceCounter, QueryPerformanceFrequency},
            Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
        },
    },
    core::GUID,
};

/// Windows' graphics kernel, and its event for a frame handed over by a program.
const GRAPHICS_KERNEL: GUID = GUID::from_u128(0x802ec45a_1e99_4b83_9920_87c98277ba9d);
const PRESENT: u16 = 184;
const PRESENT_KEYWORD: u64 = 0x0800_0000;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// The numbers both programs see.
#[repr(C)]
struct Shared {
    /// The program to watch, or 0.
    target: AtomicU32,
    /// The program that `tenths` belongs to.
    counted: AtomicU32,
    /// Frames per second times ten.
    tenths: AtomicU32,
    /// 1 while the counting program runs.
    running: AtomicU32,
}

/// The connection to the counting program. Stays open as long as the program that has it.
#[derive(Clone, Copy)]
pub struct Link(&'static Shared);

fn name(owner: u32) -> Vec<u16> {
    wide(&format!("Local\\GMatrix-fps-{owner}"))
}

impl Link {
    fn map(handle: HANDLE) -> Option<Self> {
        if handle.is_null() {
            return None;
        }
        let view = unsafe { MapViewOfFile(handle, FILE_MAP_READ | FILE_MAP_WRITE, 0, 0, mem::size_of::<Shared>()) };
        // Never unmapped, so the reference stays good.
        unsafe { (view.Value as *const Shared).as_ref() }.map(Link)
    }
    /// Makes the shared numbers for GMatrix itself.
    pub fn create() -> Option<Self> {
        let size = mem::size_of::<Shared>() as u32;
        Self::map(unsafe { CreateFileMappingW(INVALID_HANDLE_VALUE, ptr::null(), PAGE_READWRITE, 0, size, name(std::process::id()).as_ptr()) })
    }
    /// Opens those of the GMatrix with this process id.
    pub fn open(owner: u32) -> Option<Self> {
        Self::map(unsafe { OpenFileMappingW(FILE_MAP_READ | FILE_MAP_WRITE, 0, name(owner).as_ptr()) })
    }
    pub fn watch(&self, process: u32) {
        self.0.target.store(process, Ordering::Relaxed);
    }
    pub fn running(&self) -> bool {
        self.0.running.load(Ordering::Relaxed) == 1
    }
    /// Frames per second of the program, or `None` while nobody counts.
    pub fn fps(&self, process: u32) -> Option<f32> {
        (self.running() && self.0.counted.load(Ordering::Relaxed) == process).then(|| self.0.tenths.load(Ordering::Relaxed) as f32 / 10.0)
    }
}

/// When frames were presented, in counter ticks, and by whom.
struct Frames {
    process: u32,
    times: VecDeque<i64>,
}
static FRAMES: Mutex<Frames> = Mutex::new(Frames { process: 0, times: VecDeque::new() });

impl Frames {
    fn add(&mut self, process: u32, time: i64) {
        if process == self.process && process != 0 {
            self.times.push_back(time);
        }
    }
    fn per_second(&mut self, now: i64, second: i64) -> f32 {
        while self.times.front().is_some_and(|t| now - t > second) {
            self.times.pop_front();
        }
        let (Some(first), Some(last)) = (self.times.front(), self.times.back()) else { return 0.0 };
        let span = last - first;
        // Without a frame for a while, the time since then counts too.
        let span = if now - last > second / 4 { now - first } else { span };
        if self.times.len() < 2 || span <= 0 { 0.0 } else { (self.times.len() - 1) as f32 * second as f32 / span as f32 }
    }
}

unsafe extern "system" fn on_event(record: *mut EVENT_RECORD) {
    let header = unsafe { &(*record).EventHeader };
    if header.EventDescriptor.Id == PRESENT {
        FRAMES.lock().unwrap_or_else(|e| e.into_inner()).add(header.ProcessId, header.TimeStamp);
    }
}

/// The settings block of a trace session, with room for its name behind it.
#[repr(C)]
struct Session {
    properties: EVENT_TRACE_PROPERTIES,
    name: [u16; 64],
}
impl Session {
    fn new() -> Self {
        let mut s: Session = unsafe { mem::zeroed() };
        let p = &mut s.properties;
        p.Wnode.BufferSize = mem::size_of::<Session>() as u32;
        p.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
        // Times from the performance counter.
        p.Wnode.ClientContext = 1;
        p.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
        p.BufferSize = 16;
        (p.MinimumBuffers, p.MaximumBuffers) = (4, 32);
        p.LoggerNameOffset = mem::offset_of!(Session, name) as u32;
        s
    }
}
const SESSION: &str = "GMatrix frame counter";

fn control(code: EVENT_TRACE_CONTROL) {
    let mut session = Session::new();
    unsafe { ControlTraceW(mem::zeroed(), wide(SESSION).as_ptr(), &mut session.properties, code) };
}

fn start_session() -> Result<CONTROLTRACE_HANDLE> {
    let mut code = 0;
    for _ in 0..2 {
        let (mut session, mut handle) = (Session::new(), unsafe { mem::zeroed() });
        code = unsafe { StartTraceW(&mut handle, wide(SESSION).as_ptr(), &mut session.properties) };
        match code {
            0 => return Ok(handle),
            // Left over from a GMatrix that was stopped by force.
            ERROR_ALREADY_EXISTS => control(EVENT_TRACE_CONTROL_STOP),
            _ => break,
        }
    }
    Err(format!("Windows could not start counting frames (error {code})."))
}

fn listen(session: CONTROLTRACE_HANDLE, on: bool) -> u32 {
    let mut only = EVENT_FILTER_EVENT_ID { FilterIn: true, Reserved: 0, Count: 1, Events: [PRESENT] };
    let mut filter = EVENT_FILTER_DESCRIPTOR { Ptr: &mut only as *mut _ as u64, Size: mem::size_of_val(&only) as u32, Type: EVENT_FILTER_TYPE_EVENT_ID };
    let mut parameters: ENABLE_TRACE_PARAMETERS = unsafe { mem::zeroed() };
    parameters.Version = ENABLE_TRACE_PARAMETERS_VERSION_2;
    (parameters.EnableFilterDesc, parameters.FilterDescCount) = (&mut filter, 1);
    let code = if on { EVENT_CONTROL_CODE_ENABLE_PROVIDER } else { EVENT_CONTROL_CODE_DISABLE_PROVIDER };
    unsafe { EnableTraceEx2(session, &GRAPHICS_KERNEL, code, 4, PRESENT_KEYWORD, 0, 0, if on { &parameters } else { ptr::null() }) }
}

/// The administrator side: counts frames until the GMatrix with this process id ends.
pub fn count_for(owner: u32) -> bool {
    let Some(link) = Link::open(owner) else { return false };
    let parent = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, owner) };
    if parent.is_null() {
        return false;
    }
    let Ok(session) = start_session() else {
        unsafe { CloseHandle(parent) };
        return false;
    };
    thread::spawn(|| unsafe {
        let mut logger = wide(SESSION);
        let mut log: EVENT_TRACE_LOGFILEW = mem::zeroed();
        log.LoggerName = logger.as_mut_ptr();
        log.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD | PROCESS_TRACE_MODE_RAW_TIMESTAMP;
        log.Anonymous2.EventRecordCallback = Some(on_event);
        // Returns when the session is stopped.
        ProcessTrace(&OpenTraceW(&mut log), 1, ptr::null(), ptr::null());
    });
    let mut second = 0;
    unsafe { QueryPerformanceFrequency(&mut second) };
    link.0.running.store(1, Ordering::Relaxed);
    let mut watched = 0;
    while unsafe { WaitForSingleObject(parent, 200) } == WAIT_TIMEOUT {
        let target = link.0.target.load(Ordering::Relaxed);
        if target != watched {
            if (target == 0) != (watched == 0) {
                listen(session, target != 0);
            }
            watched = target;
            *FRAMES.lock().unwrap_or_else(|e| e.into_inner()) = Frames { process: target, times: VecDeque::new() };
        }
        if target == 0 {
            continue;
        }
        // Windows would otherwise hand events over only once a second.
        control(EVENT_TRACE_CONTROL_FLUSH);
        let mut now = 0;
        unsafe { QueryPerformanceCounter(&mut now) };
        let fps = FRAMES.lock().unwrap_or_else(|e| e.into_inner()).per_second(now, second);
        link.0.tenths.store((fps * 10.0) as u32, Ordering::Relaxed);
        link.0.counted.store(target, Ordering::Relaxed);
    }
    control(EVENT_TRACE_CONTROL_STOP);
    link.0.running.store(0, Ordering::Relaxed);
    unsafe { CloseHandle(parent) };
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_are_counted_over_the_last_second() {
        let mut f = Frames { process: 7, times: VecDeque::new() };
        for i in 0..200 {
            f.add(7, i * 10);
            f.add(8, i * 10);
        }
        assert_eq!(f.per_second(1995, 1000).round(), 100.0);
        assert!(f.times.len() <= 101, "old frames are forgotten");
        assert!(f.per_second(2500, 1000) < 60.0, "a program that stopped drawing slows down");
        assert_eq!(f.per_second(9000, 1000), 0.0);
    }

    #[test]
    fn two_programs_share_the_numbers() {
        let ours = Link::create().unwrap();
        let theirs = Link::open(std::process::id()).unwrap();
        ours.watch(42);
        assert_eq!((theirs.0.target.load(Ordering::Relaxed), ours.fps(42)), (42, None));
        theirs.0.running.store(1, Ordering::Relaxed);
        theirs.0.tenths.store(1441, Ordering::Relaxed);
        theirs.0.counted.store(42, Ordering::Relaxed);
        assert_eq!((ours.fps(42), ours.fps(43)), (Some(144.1), None));
        assert!(Link::open(1).is_none());
    }
}
