use super::*;
use windows::Win32::System::{ProcessStatus::*, Threading::*};

#[derive(Clone, Copy, Serialize, Deserialize)]
pub(super) struct Memory {
    private: u64, working: u64, peak: u64, handles: u32, gdi: u32, user: u32,
    #[serde(default)]
    uptime: Option<u64>,
}

impl std::fmt::Display for Memory {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "memory private-kib={} working-kib={} peak-kib={} handles={} gdi={} user={}",
            self.private, self.working, self.peak, self.handles, self.gdi, self.user)?;
        self.uptime.map_or(Ok(()), |ms| write!(f, " uptime-ms={ms}"))
    }
}

impl Memory {
    pub(super) fn sample() -> Option<Self> {
        unsafe {
            let process = GetCurrentProcess();
            let mut counters = PROCESS_MEMORY_COUNTERS_EX::default();
            let size = std::mem::size_of_val(&counters) as u32;
            counters.cb = size;
            GetProcessMemoryInfo(process, std::ptr::addr_of_mut!(counters).cast(), size).ok()?;
            let mut handles = 0;
            GetProcessHandleCount(process, &mut handles).ok()?;
            Some(Self {
                private: (counters.PrivateUsage / 1024) as u64,
                working: (counters.WorkingSetSize / 1024) as u64,
                peak: (counters.PeakWorkingSetSize / 1024) as u64,
                handles,
                gdi: GetGuiResources(process, GR_GDIOBJECTS),
                user: GetGuiResources(process, GR_USEROBJECTS),
                uptime: None,
            })
        }
    }

    fn grew(self, old: Self) -> bool {
        self.private.saturating_sub(old.private) >= 32 * 1024
            || self.handles.saturating_sub(old.handles) >= 128
            || self.gdi.saturating_sub(old.gdi) >= 64
            || self.user.saturating_sub(old.user) >= 64
    }
}

impl Recording {
    pub(super) fn sample_memory(&mut self, now: Instant) {
        if !self.active || self.sampled.is_some_and(|at| now.saturating_duration_since(at) < Duration::from_secs(60)) { return; }
        self.sampled = Some(now);
        let Some(mut sample) = Memory::sample() else { return };
        sample.uptime = self.started.map(|at| elapsed_ms(at.elapsed()));
        // Idle docks only queue a baseline, significant growth and an hourly reading.
        // Active batches also include a fresh reading before upload.
        if self.baseline.is_none_or(|(at, old)| sample.grew(old) || now.saturating_duration_since(at) >= Duration::from_secs(3600)) {
            self.baseline = Some((now, sample));
            self.detail(Detail::Memory(sample));
        } else {
            // The other readings are only sent if this run ends badly.
            self.note(BreadcrumbEvent::Detail(Detail::Memory(sample)));
            self.mirror();
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Fault {
    DockPlaceholder, IconRender, FolderIcon, TrayIcon, SearchIcon, SearchApps, SearchIndex,
    SettingsRead, SettingsInvalid, SettingsConflict, SettingsSave, SettingsApply,
}

impl Fault {
    pub(super) fn label(self) -> &'static str {
        match self {
            Self::DockPlaceholder => "dock-placeholder", Self::IconRender => "icon-render",
            Self::FolderIcon => "folder-icon", Self::TrayIcon => "tray-icon",
            Self::SearchIcon => "search-icon", Self::SearchApps => "search-apps", Self::SearchIndex => "search-index",
            Self::SettingsRead => "settings-read", Self::SettingsInvalid => "settings-invalid",
            Self::SettingsConflict => "settings-conflict", Self::SettingsSave => "settings-save",
            Self::SettingsApply => "settings-apply",
        }
    }
}

pub fn fault(kind: Fault) {
    if let Ok(mut log) = RECORDING.try_lock() && log.active {
        let now = Instant::now();
        if log.faults.get(&kind).is_some_and(|at| at.elapsed() < Duration::from_secs(300)) { return; }
        log.faults.insert(kind, now);
        log.detail(Detail::Fault(kind));
    }
}

// Hash the compile-time source basename only. Never format a panic payload or path.
pub(super) fn site(file: &str) -> u32 {
    file.rsplit(['/', '\\']).next().unwrap_or("").bytes()
        .fold(2166136261, |hash, byte| (hash ^ u32::from(byte)).wrapping_mul(16777619))
}

#[test]
fn automatic_faults_expedite_delivery_without_bypassing_backoff() {
    let mut log = Recording::default();
    let start = Instant::now();
    log.start(None, Some(start));
    log.record_operation(Operation::Hdr, Outcome::Unavailable);
    assert!(log.begin_upload(start + Duration::from_secs(15)).is_none());
    log.detail(Detail::Fault(Fault::SettingsSave));
    let due = start + Duration::from_secs(20);
    let (session, report) = log.begin_upload(due).expect("automatic fault batch");
    assert!(report.contains("fault settings-save"));
    log.detail(Detail::Fault(Fault::SearchIcon));
    log.finish_upload(session, true, due);
    assert!(log.begin_upload(due + Duration::from_secs(20)).is_none());
    let later = due + Duration::from_secs(65);
    assert!(log.begin_upload(later).unwrap().1.contains("fault search-icon"));
    log.finish_upload(session, false, later);
    log.record_operation(Operation::AppLaunch, Outcome::Failed);
    assert!(log.begin_upload(later + Duration::from_secs(90)).is_none());
    assert!(log.begin_upload(later + UPLOAD_INTERVAL).is_some());
}

#[test]
fn process_measurements_are_opt_in_and_bounded() {
    let now = Instant::now();
    let mut log = Recording::default();
    log.sample_memory(now);
    assert!(log.events.is_empty());
    log.start(None, None);
    log.sample_memory(now);
    log.sample_memory(now);
    assert_eq!(log.events.len(), 1);
    let (_, mut value) = log.baseline.unwrap();
    assert!(value.private > 0 && value.handles > 0);
    assert!(!value.grew(value));
    let old = value;
    value.private += 32768;
    assert!(value.grew(old));
    assert_eq!(site("private/path/dock.rs"), site("dock.rs"));
}

#[test]
fn isolated_panic_recovery() {
    const CHILD: &str = "DOCK_TEST_PANIC_DIR";
    if let Some(dir) = std::env::var_os(CHILD) {
        assert!(checkpoint_path().starts_with(&dir));
        std::fs::create_dir_all(crate::config::config_dir()).unwrap();
        RECORDING.lock().unwrap().start(None, Some(Instant::now()));
        install_panic_hook();
        for _ in 0..100 { fault(Fault::SearchIcon); }
        fault(Fault::SettingsConflict);
        assert!(std::panic::catch_unwind(|| panic!("private test payload")).is_err());
        let mut restarted = Recording::default();
        restarted.start(None, None);
        restarted.restore(read_checkpoint(&checkpoint_path()).unwrap());
        let report = restarted.report().unwrap();
        assert_eq!(report.matches("fault search-icon").count(), 1);
        for field in ["fault settings-conflict", "runtime panic site=", "thread=ui", "memory private-kib=", "interrupted session="] {
            assert!(report.contains(field), "{field}");
        }
        assert!(!report.contains("private test payload") && !report.contains("health.rs"));
        std::fs::remove_file(checkpoint_path()).unwrap();
        std::fs::remove_dir(crate::config::config_dir()).unwrap();
        return;
    }
    let dir = std::env::temp_dir().join(format!("dock-panic-test-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let child = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "diagnostics::health::isolated_panic_recovery"])
        .env(CHILD, &dir).env("APPDATA", &dir).env("LOCALAPPDATA", &dir).output().unwrap();
    assert!(child.status.success(), "{}", String::from_utf8_lossy(&child.stdout));
    std::fs::remove_dir(dir).unwrap();
}
