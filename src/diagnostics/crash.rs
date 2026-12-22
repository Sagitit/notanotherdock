//! What the last run left behind: a small file, mapped into memory while the dock runs.
//!
//! Windows keeps the mapped pages when a process dies, however it dies, so nothing has to be
//! saved at the moment of a crash. The crash handler only fills in numbers here: the heap may
//! already be damaged, so it must not allocate, lock or format anything.
//!
//! Windows' own heap check (0xC0000374) skips the unhandled exception filter but does reach
//! vectored handlers. Crashes that reach neither (a fast fail) are read from Windows' event log
//! at the next start (see `windows_log`).

use super::*;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, AtomicU64, AtomicUsize, Ordering::*};
use windows::Win32::Foundation::*;
use windows::Win32::System::{Diagnostics::Debug::*, LibraryLoader::GetModuleHandleW, Memory::*, SystemInformation::*, Threading::*};

const MAGIC: u32 = 0x4E41_4431;
const TEXT_BYTES: usize = 16 * 1024;
const HEAP_CORRUPTION: u32 = 0xC000_0374;
/// The code Windows itself reports when Rust aborts after a panic.
const FAST_FAIL: u32 = 0xC000_0409;
pub(super) const MAX_FRAMES: usize = 32;
/// A PC that started this soon after the last sign of life went down with the dock running.
const REBOOT_WITHIN: u64 = 10 * 60 * 10_000_000;

/// The only module names a report can hold: the receiver refuses any other.
const MODULES: [&str; 18] = [
    "dock", "ntdll", "kernelbase", "kernel32", "user32", "win32u", "combase", "ucrtbase", "dwmapi",
    "dcomp", "d2d1", "d3d11", "dxgi", "gdi32", "ole32", "shell32", "other", "unknown",
];
const OTHER: usize = 16;
const UNKNOWN: usize = 17;
static BASES: [AtomicUsize; OTHER] = [const { AtomicUsize::new(0) }; OTHER];

/// A place in a module: which one, and how far into it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Frame(u64);

impl Frame {
    fn new(module: usize, offset: u32) -> Self {
        Self((module as u64) << 32 | u64::from(offset))
    }
}

impl std::fmt::Display for Frame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let module = MODULES.get((self.0 >> 32) as usize).unwrap_or(&MODULES[UNKNOWN]);
        write!(f, "{module}+0x{:x}", self.0 as u32)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Crash { code: u32, at: Frame, count: u8, frames: [Frame; MAX_FRAMES] }

impl Crash {
    fn new(code: u32, at: Frame, stack: &[Frame]) -> Self {
        let mut frames = [Frame(0); MAX_FRAMES];
        // Windows' log names one place only: it stands for the whole stack.
        let stack = if stack.is_empty() { &[at] } else { &stack[..stack.len().min(MAX_FRAMES)] };
        frames[..stack.len()].copy_from_slice(stack);
        Self { code, at, count: stack.len() as u8, frames }
    }
}

impl std::fmt::Display for Crash {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "crash code=0x{:08x} at={} stack=", self.code, self.at)?;
        for (i, frame) in self.frames.iter().take(usize::from(self.count).clamp(1, MAX_FRAMES)).enumerate() {
            write!(f, "{}{frame}", if i == 0 { "" } else { "," })?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum End { Crash, Freeze, Shutdown, Quit, Replaced, Unknown }

impl End {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::Crash => "crash", Self::Freeze => "freeze", Self::Shutdown => "shutdown",
            Self::Quit => "quit", Self::Replaced => "replaced", Self::Unknown => "unknown",
        }
    }

    pub(super) fn unexpected(self) -> bool {
        matches!(self, Self::Crash | Self::Freeze | Self::Unknown)
    }
}

const RUNNING: u32 = 0;
const QUIT: u32 = 1;
const SHUTDOWN: u32 = 2;
const REPLACED: u32 = 3;

/// The file, as it lies in memory. Plain numbers only, so any bytes are a valid one.
#[repr(C)]
struct Run {
    magic: AtomicU32,
    pid: AtomicU32,
    created: AtomicU64,
    id: [AtomicU32; 4],
    /// The last sign of life, as a Windows file time, and how long the dock had run by then.
    seen: AtomicU64,
    uptime: AtomicU64,
    /// How long the dock had run when this recording began.
    began: AtomicU64,
    ended: AtomicU32,
    stalled: AtomicU32,
    crashed: AtomicU32,
    code: AtomicU32,
    at: AtomicU64,
    count: AtomicU32,
    /// Which text is whole: the other one is being written.
    current: AtomicU32,
    frames: [AtomicU64; MAX_FRAMES],
    lengths: [AtomicU32; 2],
    texts: [[u8; TEXT_BYTES]; 2],
}

static RUN: AtomicPtr<Run> = AtomicPtr::new(std::ptr::null_mut());
static STARTED: AtomicU64 = AtomicU64::new(0);
static HANDLING: AtomicBool = AtomicBool::new(false);
static PREVIOUS_FILTER: AtomicUsize = AtomicUsize::new(0);

fn run() -> Option<&'static Run> {
    unsafe { RUN.load(Acquire).as_ref() }
}

pub(super) fn path() -> std::path::PathBuf {
    crate::config::config_dir().join("diagnostics-run.bin")
}

fn file_time(t: FILETIME) -> u64 {
    u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime)
}

fn now() -> u64 {
    file_time(unsafe { GetSystemTimeAsFileTime() })
}

/// What the last run left.
#[derive(Clone)]
pub(super) struct Previous {
    pub(super) id: [u8; 16],
    pub(super) uptime: u64,
    pub(super) text: Option<String>,
    pub(super) crash: Option<Crash>,
    began: u64,
    pid: u32,
    created: u64,
    seen: u64,
    ended: u32,
    stalled: bool,
}

impl Previous {
    /// When it ended, on the clock its events use.
    pub(super) fn at(&self) -> u64 {
        self.uptime.saturating_sub(self.began)
    }

    /// How it ended, going by its own notes and, failing those, by Windows' log. `None` while
    /// only that log could still tell.
    pub(super) fn end(&self, logged: bool, booted: u64) -> Option<End> {
        if self.crash.is_some() || logged {
            return Some(End::Crash);
        }
        match self.ended {
            QUIT => Some(End::Quit),
            SHUTDOWN => Some(End::Shutdown),
            REPLACED => Some(End::Replaced),
            _ if self.stalled => Some(End::Freeze),
            _ if booted > self.seen && booted - self.seen < REBOOT_WITHIN => Some(End::Shutdown),
            _ => None,
        }
    }
}

/// When this PC started, as a file time.
pub(super) fn booted() -> u64 {
    now().saturating_sub(unsafe { GetTickCount64() } * 10_000)
}

fn read(path: &std::path::Path) -> Option<Previous> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.len() != std::mem::size_of::<Run>() {
        return None;
    }
    // On the heap and aligned: the file's bytes are neither.
    let mut copy = vec![0u64; bytes.len().div_ceil(8)];
    let run = unsafe {
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), copy.as_mut_ptr().cast::<u8>(), bytes.len());
        &*copy.as_ptr().cast::<Run>()
    };
    if run.magic.load(Relaxed) != MAGIC {
        return None;
    }
    let mut id = [0; 16];
    for (part, word) in id.chunks_exact_mut(4).zip(&run.id) {
        part.copy_from_slice(&word.load(Relaxed).to_le_bytes());
    }
    let crash = (run.crashed.load(Relaxed) != 0).then(|| {
        let count = (run.count.load(Relaxed) as usize).min(MAX_FRAMES);
        let frames: Vec<_> = run.frames[..count].iter().map(|f| Frame(f.load(Relaxed))).collect();
        Crash::new(run.code.load(Relaxed), Frame(run.at.load(Relaxed)), &frames)
    });
    let slot = (run.current.load(Relaxed) & 1) as usize;
    let text = run.texts[slot].get(..run.lengths[slot].load(Relaxed) as usize)
        .and_then(|t| std::str::from_utf8(t).ok()).filter(|t| !t.is_empty()).map(str::to_string);
    Some(Previous {
        id, text, crash, uptime: run.uptime.load(Relaxed), began: run.began.load(Relaxed), pid: run.pid.load(Relaxed), created: run.created.load(Relaxed),
        seen: run.seen.load(Relaxed), ended: run.ended.load(Relaxed), stalled: run.stalled.load(Relaxed) != 0,
    })
}

/// Starts this run's file, and returns what the last run left in it.
pub(super) fn open(id: Option<[u8; 16]>) -> Option<Previous> {
    use std::os::windows::io::AsRawHandle;
    let path = path();
    let previous = read(&path);
    close();
    let file = path.parent().and_then(|dir| std::fs::create_dir_all(dir).ok())
        .and_then(|()| std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(true).open(&path).ok());
    let size = std::mem::size_of::<Run>();
    let view = file.filter(|f| f.set_len(size as u64).is_ok()).and_then(|file| unsafe {
        let mapping = CreateFileMappingW(HANDLE(file.as_raw_handle()), None, PAGE_READWRITE, 0, size as u32, None).ok()?;
        let view = MapViewOfFile(mapping, FILE_MAP_WRITE, 0, 0, size);
        let _ = CloseHandle(mapping);
        (!view.Value.is_null()).then_some(view.Value.cast::<Run>())
    });
    if let Some(view) = view {
        let run = unsafe { &*view };
        let mut times = [FILETIME::default(); 4];
        let [created, a, b, c] = &mut times;
        unsafe { let _ = GetProcessTimes(GetCurrentProcess(), created, a, b, c); }
        run.pid.store(std::process::id(), Relaxed);
        run.created.store(file_time(times[0]), Relaxed);
        for (word, part) in run.id.iter().zip(id.unwrap_or_default().chunks_exact(4)) {
            word.store(u32::from_le_bytes([part[0], part[1], part[2], part[3]]), Relaxed);
        }
        run.began.store(uptime(), Relaxed);
        run.uptime.store(uptime(), Relaxed);
        run.seen.store(now(), Relaxed);
        run.magic.store(MAGIC, Release);
        find_modules();
        RUN.store(view, Release);
    }
    previous
}

/// Lets go of the file, so it can be deleted.
fn close() {
    let run = RUN.swap(std::ptr::null_mut(), AcqRel);
    if !run.is_null() {
        unsafe { let _ = UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: run.cast() }); }
    }
}

pub(super) fn forget() {
    close();
    let _ = std::fs::remove_file(path());
}

/// Keeps the recent events. Called with the recording locked: one writer at a time.
pub(super) fn save(text: &str) {
    let Some(run) = run().filter(|_| text.len() <= TEXT_BYTES) else { return };
    let slot = (run.current.load(Relaxed) & 1) ^ 1;
    unsafe {
        let to = std::ptr::addr_of!(run.texts[slot as usize]).cast::<u8>().cast_mut();
        std::ptr::copy_nonoverlapping(text.as_ptr(), to, text.len());
    }
    run.lengths[slot as usize].store(text.len() as u32, Relaxed);
    run.current.store(slot, Release);
}

/// Every few seconds, with the recording locked: the dock is still there.
pub(super) fn alive() {
    let Some(run) = run() else { return };
    run.seen.store(now(), Relaxed);
    run.uptime.store(uptime(), Relaxed);
    find_modules();
}

pub(super) fn stalled(yes: bool) {
    if let Some(run) = run() { run.stalled.store(yes.into(), Relaxed); }
}

pub(super) fn ending(end: End) {
    let Some(run) = run() else { return };
    let end = match end { End::Shutdown => SHUTDOWN, End::Replaced => REPLACED, _ => QUIT };
    run.uptime.store(uptime(), Relaxed);
    let _ = run.ended.compare_exchange(RUNNING, end, Relaxed, Relaxed);
}

/// How long the dock has run, also from before diagnostics were turned on.
pub(super) fn uptime() -> u64 {
    unsafe { GetTickCount64() }.saturating_sub(STARTED.load(Relaxed))
}

/// Where each known module sits, looked up ahead: asking during a crash could wait forever on
/// the loader.
fn find_modules() {
    for (name, base) in MODULES.iter().zip(&BASES) {
        let found = unsafe {
            if *name == "dock" { GetModuleHandleW(None) } else { GetModuleHandleW(&windows::core::HSTRING::from(format!("{name}.dll"))) }
        };
        base.store(found.map_or(0, |m| m.0 as usize), Relaxed);
    }
}

fn memory_at(address: u64) -> MEMORY_BASIC_INFORMATION {
    let mut info = MEMORY_BASIC_INFORMATION::default();
    unsafe { VirtualQuery(Some(address as *const _), &mut info, std::mem::size_of_val(&info)); }
    info
}

fn place(address: u64) -> Frame {
    let info = memory_at(address);
    let base = info.AllocationBase as usize;
    if info.Type != MEM_IMAGE || base == 0 {
        return Frame::new(UNKNOWN, 0);
    }
    let module = BASES.iter().position(|b| b.load(Relaxed) == base).unwrap_or(OTHER);
    Frame::new(module, (address - base as u64) as u32)
}

/// The processor's state has to lie on a 16-byte boundary.
#[repr(C, align(16))]
struct Registers(CONTEXT);

/// Notes a crash. No heap, no locks of ours: only the mapped file and the stack.
unsafe fn note(code: u32, at: u64, context: *const CONTEXT) {
    let Some(run) = run() else { return };
    if HANDLING.swap(true, AcqRel) { return; }
    run.code.store(code, Relaxed);
    run.at.store(place(at).0, Relaxed);
    run.uptime.store(uptime(), Relaxed);
    run.seen.store(now(), Relaxed);
    // From here it counts, even if reading a damaged stack fails too.
    run.crashed.store(1, Release);
    if context.is_null() { return; }
    unsafe {
        let mut state = Registers(*context);
        for (i, frame) in run.frames.iter().enumerate() {
            let pc = state.0.Rip;
            if pc == 0 && i > 0 { break; }
            frame.store(place(pc).0, Relaxed);
            run.count.store(i as u32 + 1, Release);
            let before = state.0.Rsp;
            let mut base = 0;
            let entry = RtlLookupFunctionEntry(pc, &mut base, None);
            if entry.is_null() {
                // A function that never moved the stack (or a jump to nowhere): the way back is on top.
                let top = memory_at(state.0.Rsp);
                if state.0.Rsp % 8 != 0 || top.State != MEM_COMMIT || top.Protect != PAGE_READWRITE { break; }
                state.0.Rip = *(state.0.Rsp as *const u64);
                state.0.Rsp += 8;
            } else {
                let (mut data, mut establisher) = (std::ptr::null_mut(), 0);
                RtlVirtualUnwind(RTL_VIRTUAL_UNWIND_HANDLER_TYPE(0), base, pc, entry, &mut state.0, &mut data, &mut establisher, None);
            }
            if state.0.Rsp <= before { break; }
        }
    }
}

const EXCEPTION_CONTINUE_SEARCH: i32 = 0;

unsafe extern "system" fn first_look(info: *mut EXCEPTION_POINTERS) -> i32 {
    unsafe {
        let record = &*(*info).ExceptionRecord;
        // Everything else may still be handled by whoever expects it.
        if record.ExceptionCode.0 as u32 == HEAP_CORRUPTION {
            note(HEAP_CORRUPTION, record.ExceptionAddress as u64, (*info).ContextRecord);
        }
    }
    EXCEPTION_CONTINUE_SEARCH
}

unsafe extern "system" fn last_look(info: *const EXCEPTION_POINTERS) -> i32 {
    unsafe {
        let record = &*(*info).ExceptionRecord;
        note(record.ExceptionCode.0 as u32, record.ExceptionAddress as u64, (*info).ContextRecord);
        let before: LPTOP_LEVEL_EXCEPTION_FILTER = std::mem::transmute(PREVIOUS_FILTER.load(Relaxed));
        before.map_or(EXCEPTION_CONTINUE_SEARCH, |f| f(info))
    }
}

/// Watches for crashes. Notes nothing unless diagnostics are on (there's no file then).
pub(super) fn watch() {
    unsafe {
        STARTED.store(GetTickCount64(), Relaxed);
        AddVectoredExceptionHandler(1, Some(first_look));
        let before = SetUnhandledExceptionFilter(Some(last_look));
        PREVIOUS_FILTER.store(before.map_or(0, |f| f as usize), Relaxed);
    }
}

/// A panic is about to end the dock (published builds don't recover from one).
pub(super) fn panicked() {
    if cfg!(panic = "abort") {
        unsafe {
            let mut state: Registers = std::mem::zeroed();
            RtlCaptureContext(&mut state.0);
            note(FAST_FAIL, state.0.Rip, &state.0);
        }
    }
}

/// Windows' own record of that run's crash, if it made one: the event has to name the same
/// process, by number and start time.
pub(super) fn windows_log(previous: &Previous) -> Option<Crash> {
    use windows::Win32::System::EventLog::*;
    use windows::core::w;
    struct Event(EVT_HANDLE);
    impl Drop for Event {
        fn drop(&mut self) { unsafe { let _ = EvtClose(self.0); } }
    }
    unsafe {
        let found = Event(EvtQuery(None, w!("Application"),
            w!("*[System[Provider[@Name='Application Error'] and (EventID=1000)]]"),
            EvtQueryChannelPath.0 | EvtQueryReverseDirection.0).ok()?);
        for _ in 0..64 {
            let (mut next, mut count) = ([0isize], 0);
            if EvtNext(found.0, &mut next, 1000, 0, &mut count).is_err() || count == 0 { return None; }
            let event = Event(EVT_HANDLE(next[0]));
            let mut text = vec![0u16; 16 * 1024];
            let (mut used, mut properties) = (0, 0);
            if EvtRender(None, event.0, EvtRenderEventXml.0, (text.len() * 2) as u32, Some(text.as_mut_ptr().cast()), &mut used, &mut properties).is_err() {
                continue;
            }
            text.truncate((used as usize / 2).saturating_sub(1));
            if let Some(crash) = logged_crash(&String::from_utf16_lossy(&text), previous.pid, previous.created) {
                return Some(crash);
            }
        }
    }
    None
}

/// Takes the code and place out of one "Application Error" event, if it is about this process.
fn logged_crash(xml: &str, pid: u32, created: u64) -> Option<Crash> {
    let data: Vec<&str> = xml.split("<Data").skip(1)
        .map(|d| d.split_once('>').and_then(|(_, d)| d.split_once("</Data>")).map_or("", |(d, _)| d.trim())).collect();
    let hex = |i: usize| data.get(i).and_then(|d| u64::from_str_radix(d.trim_start_matches("0x"), 16).ok());
    // In order: app, its version and date, module, its version and date, code, offset, process, its start.
    if hex(8)? != u64::from(pid) || hex(9)? != created { return None; }
    let name = data[3].to_ascii_lowercase();
    let module = if name == data[0].to_ascii_lowercase() { 0 } else {
        MODULES[1..OTHER].iter().position(|m| name.strip_suffix(".dll") == Some(m)).map_or(
            if name == "unknown" { UNKNOWN } else { OTHER }, |i| i + 1)
    };
    Some(Crash::new(u32::try_from(hex(6)?).ok()?, Frame::new(module, hex(7)? as u32), &[]))
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVENT: &str = "<Event><System><EventID>1000</EventID></System><EventData><Data Name='AppName'>HarborDock.exe</Data><Data Name='AppVersion'>1.4.11.0</Data>\
        <Data Name='AppTimeStamp'>00000000</Data><Data Name='ModuleName'>ntdll.dll</Data><Data Name='ModuleVersion'>10.0.26100.1</Data><Data Name='ModuleTimeStamp'>1234abcd</Data>\
        <Data Name='ExceptionCode'>c0000374</Data><Data Name='FaultingOffset'>0000000000112f75</Data><Data Name='ProcessId'>0x1f40</Data><Data Name='ProcessCreationTime'>0x1dc5f3a00000001</Data>\
        <Data Name='AppPath'>C:\\Users\\Someone\\HarborDock.exe</Data></EventData></Event>";

    #[test]
    fn windows_log_entry_counts_only_for_the_same_process_and_leaves_names_behind() {
        let (pid, created) = (0x1f40, 0x1dc5f3a00000001);
        let crash = logged_crash(EVENT, pid, created).unwrap().to_string();
        assert_eq!(crash, "crash code=0xc0000374 at=ntdll+0x112f75 stack=ntdll+0x112f75");
        assert!(logged_crash(EVENT, pid + 1, created).is_none());
        assert!(logged_crash(EVENT, pid, created + 1).is_none());
        assert!(logged_crash("<Event/>", pid, created).is_none());
        let secret = logged_crash(&EVENT.replace("ntdll.dll", "Secret plugin.dll"), pid, created).unwrap().to_string();
        assert!(secret.contains("at=other+0x112f75") && !secret.contains("ecret"));
        assert!(logged_crash(&EVENT.replace("ntdll.dll", "HarborDock.exe"), pid, created).unwrap().to_string().contains("at=dock+"));
    }

    #[test]
    fn each_way_of_ending_is_told_apart() {
        let run = Previous { id: [1; 16], uptime: 5, began: 2, text: None, crash: None, pid: 1, created: 1, seen: 100 * REBOOT_WITHIN, ended: RUNNING, stalled: false };
        let long_ago = run.seen - 1;
        // Turned on 2 ms into the run: its events count from there, its uptime does not.
        assert_eq!((run.uptime, run.at()), (5, 3));
        assert_eq!(run.end(false, long_ago), None);
        assert_eq!(run.end(true, long_ago), Some(End::Crash));
        assert_eq!(run.end(false, run.seen + 1), Some(End::Shutdown));
        assert_eq!(run.end(false, run.seen + REBOOT_WITHIN), None);
        assert_eq!(Previous { stalled: true, ..run.clone() }.end(false, long_ago), Some(End::Freeze));
        for (ended, end) in [(QUIT, End::Quit), (SHUTDOWN, End::Shutdown), (REPLACED, End::Replaced)] {
            assert_eq!(Previous { ended, ..run.clone() }.end(false, long_ago), Some(end));
        }
        let crash = Some(Crash::new(1, Frame::new(0, 1), &[]));
        assert_eq!(Previous { ended: QUIT, crash, ..run }.end(false, long_ago), Some(End::Crash));
    }

    /// A real crash, in a process of its own: what it was doing and where it crashed are there
    /// afterwards.
    #[test]
    fn a_crash_leaves_its_place_and_the_last_moments_behind() {
        const CHILD: &str = "DOCK_TEST_CRASH_DIR";
        const CODE: u32 = 0xE0DC_0001;
        if std::env::var_os(CHILD).is_some() {
            unsafe { SetErrorMode(SEM_NOGPFAULTERRORBOX); }
            let mut log = Recording::default();
            log.start(None, Some(Instant::now()));
            log.run = Some([7; 16]);
            watch();
            assert!(open(log.run).is_none());
            log.window(false);
            log.record_operation(Operation::Weather, Outcome::Succeeded);
            unsafe { RaiseException(CODE, 1, None); }
            return;
        }
        let dir = std::env::temp_dir().join(format!("dock-crash-test-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "diagnostics::crash::tests::a_crash_leaves_its_place_and_the_last_moments_behind"])
            .env(CHILD, &dir).env("APPDATA", &dir).env("LOCALAPPDATA", &dir).output().unwrap();
        assert_eq!(child.status.code().map(|c| c as u32), Some(CODE), "{}", String::from_utf8_lossy(&child.stdout));
        let sub = if cfg!(feature = "store") { "HarborDock.Store" } else { "HarborDock" };
        let previous = read(&dir.join(sub).join("diagnostics-run.bin")).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!((previous.id, previous.end(false, 0)), ([7; 16], Some(End::Crash)));
        let crash = previous.crash.unwrap().to_string();
        assert!(crash.starts_with("crash code=0xe0dc0001 at=kernelbase+0x"), "{crash}");
        assert!(crash.matches("dock+0x").count() >= 2, "{crash}");
        let last: Checkpoint = serde_json::from_str(previous.text.as_deref().unwrap()).unwrap();
        let mut log = Recording::default();
        log.start(None, Some(Instant::now()));
        log.restore_end(&previous, End::Crash, previous.crash, &last);
        let report = log.report().unwrap();
        for line in ["Previous Detail window minimized", "Previous App weather succeeded", "Previous Detail crash code=0xe0dc0001",
            "Previous Detail ended crash session=07070707070707070707070707070707 uptime-ms="] {
            assert!(report.contains(line), "{line}: {report}");
        }
    }

    #[test]
    fn the_build_is_named_once_however_long_the_run() {
        let mut log = Recording::default();
        log.start(None, Some(Instant::now()));
        log.switches = Some((1, 1));
        log.describe(9);
        // Enough to push it out of the unsent events, but not out of the last moments.
        for code in 0..CHECKPOINT_EVENTS as u32 + 1 { log.detail(Detail::GraphicsError(code)); }
        let last = Checkpoint { trail: log.trail.iter().copied().collect(), build: log.build, ..log.checkpoint(false) };
        assert!(!last.events.iter().any(|e| matches!(e.event, BreadcrumbEvent::Detail(Detail::Build(_)))));
        let previous = Previous { id: [1; 16], uptime: 5, began: 0, text: None, crash: None, pid: 1, created: 1, seen: 1, ended: RUNNING, stalled: false };
        let mut next = Recording::default();
        next.start(None, Some(Instant::now()));
        next.restore_end(&previous, End::Unknown, None, &last);
        let report = next.report().unwrap();
        assert_eq!(report.matches("Previous Detail build version=").count(), 1, "{report}");
        assert_eq!(report.matches("Previous Detail graphics error=").count(), CHECKPOINT_EVENTS + 1, "{report}");
    }

    #[test]
    fn longest_crash_line_fits_and_names_nothing_else() {
        let crash = Crash::new(5, Frame::new(99, u32::MAX), &[Frame::new(OTHER, 7); 50]);
        let text = crash.to_string();
        assert!(text.starts_with("crash code=0x00000005 at=unknown+0xffffffff stack=other+0x7,"));
        assert_eq!(text.matches("other+0x7").count(), MAX_FRAMES);
        let saved: Crash = serde_json::from_str(&serde_json::to_string(&crash).unwrap()).unwrap();
        assert_eq!(saved, crash);
    }
}
