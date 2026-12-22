//! Opt-in support recording and delivery.

use std::collections::VecDeque;
use std::io::Read;
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use serde::{Deserialize, Serialize};

mod build;
mod crash;
mod health;
pub use crash::End;
pub use health::{Fault, fault};
use health::Memory;

const MAX_EVENTS: usize = 128;
const CHECKPOINT_EVENTS: usize = 16;
const CHECKPOINT_BYTES: u64 = 16 * 1024;
/// How many of the latest events are kept for a run that ends badly, sent already or not.
const TRAIL_EVENTS: usize = 24;
const UPLOAD_INTERVAL: Duration = Duration::from_secs(5 * 60);
const ENDPOINT: Option<&str> = option_env!("HARBOR_DIAGNOSTICS_ENDPOINT");
pub const WM_APP_DELIVERY: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 83;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Delivery {
    #[default]
    Idle,
    Sending,
    Sent,
    Partial,
    Failed,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub enum Operation {
    AppLaunch, ExplorerLaunch, QuickSettings, Hdr, PowerMode, Wifi, Bluetooth,
    AudioOutput, Microphone, AudioDevice, Graphics, Settings, Weather, Stocks, Updater,
}

impl Operation {
    fn label(self) -> &'static str {
        match self {
            Self::AppLaunch => "app-launch",
            Self::ExplorerLaunch => "explorer-launch",
            Self::QuickSettings => "quick-settings",
            Self::Hdr => "hdr",
            Self::PowerMode => "power-mode",
            Self::Wifi => "wifi",
            Self::Bluetooth => "bluetooth",
            Self::AudioOutput => "audio-output",
            Self::Microphone => "microphone",
            Self::AudioDevice => "audio-device",
            Self::Graphics => "graphics",
            Self::Settings => "settings",
            Self::Weather => "weather",
            Self::Stocks => "stocks",
            Self::Updater => "updater",
        }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub enum Outcome {
    Started,
    Succeeded,
    Unavailable,
    Failed,
    WindowsError(u32),
    Enabled,
    Disabled,
    RecoveryNeeded,
}

impl Outcome {
    pub fn availability(available: bool) -> Self {
        if available { Self::Succeeded } else { Self::Unavailable }
    }

    pub fn result(succeeded: bool) -> Self {
        if succeeded { Self::Succeeded } else { Self::Failed }
    }

    pub fn windows_result(result: windows::core::Result<()>) -> Self {
        result.map_or_else(|error| Self::WindowsError(error.code().0 as u32), |_| Self::Succeeded)
    }
}

impl std::fmt::Display for Outcome {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Started => f.write_str("started"),
            Self::Succeeded => f.write_str("succeeded"),
            Self::Unavailable => f.write_str("unavailable"),
            Self::Failed => f.write_str("failed"),
            Self::WindowsError(code) => write!(f, "failed (0x{code:08X})"),
            Self::Enabled => f.write_str("enabled"),
            Self::Disabled => f.write_str("disabled"),
            Self::RecoveryNeeded => f.write_str("recovery needed"),
        }
    }
}

pub struct Activity {
    session: u64,
    operation: Operation,
    started: Instant,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub enum NetworkStep { WeatherLocation, WeatherForecast, UpdateFeed, UpdateInstaller }

impl NetworkStep {
    fn label(self) -> &'static str {
        match self {
            Self::WeatherLocation => "weather-location", Self::WeatherForecast => "weather-forecast",
            Self::UpdateFeed => "update-feed", Self::UpdateInstaller => "update-installer",
        }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub enum StepIssue { UnknownLocation, ForecastData, UpdateManifest, UpdateStorage, UpdateVerification }

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Recovery { Requested, Restarting, Succeeded, Failed }

#[derive(Clone, Copy, Serialize, Deserialize)]
enum Timed { Weather, Updater }

#[derive(Clone, Copy, Serialize, Deserialize)]
enum ResultKind { Succeeded, Failed, Unavailable }

#[derive(Clone, Copy, Serialize, Deserialize)]
enum Detail {
    Network { step: NetworkStep, ms: u64, status: Option<u16>, failure: Option<crate::net::Failure> },
    Timing { operation: Timed, result: ResultKind, ms: u64 },
    Step(StepIssue),
    Startup { ready: bool, ms: u64 },
    Capabilities { monitors: u16, hdr: Option<bool>, audio: bool },
    GraphicsError(u32),
    GraphicsRecovery(Recovery),
    Interrupted,
    InterruptedRun([u8; 16]),
    Panic,
    PanicSite { site: u32, line: u32, column: u32, ui: bool },
    Memory(Memory),
    Fault(Fault),
    UiStall { ms: u64, recovered: bool },
    BinSlow,
    PanelBrightness { write: bool, ok: bool },
    Window { restored: bool },
    Build(build::Build),
    Ended { end: End, run: [u8; 16], uptime: u64 },
    Crash(crash::Crash),
}

impl std::fmt::Display for Detail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match *self {
            Self::Network { step, ms, status, failure } => {
                write!(f, "network {} duration={ms}ms http=", step.label())?;
                match status.filter(|code| (100..=599).contains(code)) {
                    Some(code) => write!(f, "{code}")?,
                    None => f.write_str("none")?,
                }
                match failure { Some(failure) => write!(f, " result={failure}"), None => f.write_str(" result=ok") }
            }
            Self::Timing { operation, result, ms } => {
                let operation = match operation { Timed::Weather => "weather", Timed::Updater => "updater" };
                let result = match result {
                    ResultKind::Succeeded => "succeeded", ResultKind::Failed => "failed", ResultKind::Unavailable => "unavailable",
                };
                write!(f, "timing {operation} {result} duration={ms}ms")
            }
            Self::Step(issue) => f.write_str(match issue {
                StepIssue::UnknownLocation => "weather-location unavailable",
                StepIssue::ForecastData => "weather-forecast invalid-data",
                StepIssue::UpdateManifest => "update-manifest invalid-data",
                StepIssue::UpdateStorage => "update-install storage-error",
                StepIssue::UpdateVerification => "update-install verification-failed",
            }),
            Self::Startup { ready, ms } => write!(f, "dock-startup {} duration={ms}ms", if ready { "ready" } else { "failed" }),
            Self::Capabilities { monitors, hdr, audio } => {
                let hdr = match hdr { Some(true) => "enabled", Some(false) => "disabled", None => "unavailable" };
                write!(f, "capabilities monitors={monitors} hdr={hdr} audio={}", if audio { "available" } else { "unavailable" })
            }
            Self::GraphicsError(code) => write!(f, "graphics error=0x{code:08X}"),
            Self::GraphicsRecovery(recovery) => {
                let state = match recovery {
                    Recovery::Requested => "requested", Recovery::Restarting => "restarting", Recovery::Succeeded => "succeeded", Recovery::Failed => "failed",
                };
                write!(f, "graphics recovery {state}")
            }
            Self::InterruptedRun(id) => write!(f, "previous-session interrupted session={:032x}", u128::from_be_bytes(id)),
            Self::PanicSite { site, line, column, ui } => write!(f, "runtime panic site={site:08x} line={line} column={column} thread={}", if ui { "ui" } else { "worker" }),
            Self::Memory(value) => write!(f, "{value}"),
            Self::Fault(kind) => write!(f, "fault {}", kind.label()),
            Self::Panic => f.write_str("runtime panic"),
            Self::UiStall { ms, recovered } => write!(f, "ui {} duration={ms}ms", if recovered { "recovered" } else { "unresponsive" }),
            Self::BinSlow => f.write_str("recycle-bin slow"),
            Self::PanelBrightness { write, ok } => write!(f, "panel-brightness {} {}",
                if write { "write" } else { "read" }, if ok { "succeeded" } else { "unavailable" }),
            Self::Interrupted => f.write_str("previous-session interrupted"),
            Self::Window { restored } => f.write_str(if restored { "window restored" } else { "window minimized" }),
            Self::Build(build) => write!(f, "{build}"),
            Self::Ended { end, run, uptime } => write!(f, "ended {} session={:032x} uptime-ms={uptime}", end.label(), u128::from_be_bytes(run)),
            Self::Crash(crash) => write!(f, "{crash}"),
        }
    }
}

#[derive(Clone, Copy, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Breadcrumb { ms: u64, event: BreadcrumbEvent }

#[derive(Clone, Copy, Serialize, Deserialize)]
enum BreadcrumbEvent { App(Operation, Outcome), Detail(Detail) }

impl std::fmt::Display for BreadcrumbEvent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::App(operation, outcome) => write!(f, "App {} {outcome}", operation.label()),
            Self::Detail(detail) => write!(f, "Detail {detail}"),
        }
    }
}

struct Line { text: String, breadcrumb: Option<Breadcrumb> }

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Checkpoint {
    #[serde(default)] run: Option<[u8;16]>, clean: bool, repair: bool, events: Vec<Breadcrumb>,
    /// The latest events, sent already or not. Only for a run that ended badly.
    #[serde(default, skip_serializing_if = "Vec::is_empty")] trail: Vec<Breadcrumb>,
    #[serde(default, skip_serializing_if = "Option::is_none")] build: Option<Breadcrumb>,
}

fn elapsed_ms(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

pub fn delivery_available() -> bool {
    !cfg!(feature = "store") && ENDPOINT.is_some_and(|url| url.starts_with("https://") && url.ends_with("/v1/reports"))
}

#[derive(Clone, Copy)]
pub enum BrightnessScope {
    Disabled,
    CurrentDisplay,
    AllDisplays,
}

#[derive(Clone, Copy)]
pub enum BrightnessError {
    MonitorCount(u32),
    NoPhysicalMonitor,
    MonitorHandles(u32),
    Read(u32),
    InvalidRange,
}

impl std::fmt::Display for BrightnessError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::MonitorCount(code) => write!(f, "GetNumberOfPhysicalMonitorsFromHMONITOR failed (0x{code:08X})"),
            Self::NoPhysicalMonitor => f.write_str("Windows returned no physical monitors"),
            Self::MonitorHandles(code) => write!(f, "GetPhysicalMonitorsFromHMONITOR failed (0x{code:08X})"),
            Self::Read(code) => write!(f, "GetMonitorBrightness failed (0x{code:08X})"),
            Self::InvalidRange => f.write_str("monitor returned an invalid brightness range or value"),
        }
    }
}

pub enum BrightnessEvent {
    Reading(usize),
    Result { display: usize, error: Option<BrightnessError> },
    Finished { sliders: usize, applied: bool },
}

#[derive(Clone, Copy)]
pub struct Probe {
    session: u64,
    number: u64,
}

#[derive(Default)]
struct Recording {
    active: bool,
    next_upload: Option<Instant>,
    failed_uploads: u32,
    urgent_at: Option<Instant>,
    last_upload: Option<Instant>,
    delivery: Delivery,
    session: u64,
    run: Option<[u8;16]>,
    maintainer: bool,
    sampled: Option<Instant>,
    baseline: Option<(Instant, Memory)>,
    faults: std::collections::HashMap<Fault, Instant>,
    probes: u64,
    started: Option<Instant>,
    windows_build: Option<u32>,
    events: VecDeque<Line>,
    in_flight: VecDeque<Line>,
    trail: VecDeque<Breadcrumb>,
    switches: Option<(u16, u16)>,
    build: Option<Breadcrumb>,
    last_report: Option<String>,
    checkpoint_dirty: bool,
    repair: bool,
}

impl Recording {
    fn start(&mut self, windows_build: Option<u32>, automatic_start: Option<Instant>) {
        *self = Self {
            active: true,
            run: unsafe { windows::Win32::System::Com::CoCreateGuid() }.ok().map(|g| g.to_u128().to_be_bytes()),
            maintainer: std::env::var_os("LOCALAPPDATA").is_some_and(|dir|
                std::path::PathBuf::from(dir).join("HarborDock").join("diagnostics-maintainer").is_file()),
            next_upload: automatic_start.map(|now| now + UPLOAD_INTERVAL),
            session: self.session.wrapping_add(1),
            started: Some(automatic_start.unwrap_or_else(Instant::now)),
            windows_build,
            ..Self::default()
        };
    }

    fn begin_upload(&mut self, now: Instant) -> Option<(u64, String)> {
        let normal = self.next_upload?;
        let urgent = self.failed_uploads == 0
            && self.urgent_at.is_some_and(|due| now >= due)
            && self.last_upload.is_none_or(|last| now.saturating_duration_since(last) >= Duration::from_secs(60));
        if (now < normal && !urgent) || self.delivery == Delivery::Sending || self.events.is_empty() {
            return None;
        }
        if self.events.len() < MAX_EVENTS && !self.events.back().is_some_and(|line| line.text.contains("Detail memory ")) && let Some(value) = Memory::sample() {
            // An upload snapshot must not displace a crash breadcrumb.
            self.push(format!("Detail {value}"));
        }
        let report = self.report()?;
        self.urgent_at = None;
        self.last_upload = Some(now);
        self.in_flight = std::mem::take(&mut self.events);
        self.last_report = Some(report.clone());
        self.delivery = Delivery::Sending;
        Some((self.session, report))
    }

    fn partial_upload(&mut self, session: u64, now: Instant) {
        if self.session != session || self.delivery != Delivery::Sending { return; }
        // Put omitted lines at the retry end so intervening activity cannot
        // immediately evict them from the bounded restart checkpoint.
        let withheld = std::mem::take(&mut self.in_flight);
        for line in withheld.into_iter().filter(|line| legacy_omits(&line.text)) {
            self.push_line(line);
        }
        self.finish_upload(session, false, now);
        self.delivery = Delivery::Partial;
        self.checkpoint_dirty = true;
    }

    fn finish_upload(&mut self, session: u64, sent: bool, now: Instant) {
        if self.session != session || self.delivery != Delivery::Sending {
            return;
        }
        if sent {
            self.in_flight.clear();
            self.failed_uploads = 0;
            self.delivery = Delivery::Sent;
            self.next_upload = Some(now + UPLOAD_INTERVAL);
            self.checkpoint_dirty = true;
        } else {
            let delay = (UPLOAD_INTERVAL * (1 << self.failed_uploads)).min(Duration::from_secs(3600));
            self.failed_uploads = (self.failed_uploads + 1).min(4);
            self.in_flight.append(&mut self.events);
            self.in_flight.drain(..self.in_flight.len().saturating_sub(MAX_EVENTS));
            self.events = std::mem::take(&mut self.in_flight);
            self.delivery = Delivery::Failed;
            self.next_upload = Some(now + delay);
        }
    }

    fn discard(&mut self) {
        *self = Self { session: self.session, ..Self::default() };
    }

    fn record_operation(&mut self, operation: Operation, outcome: Outcome) {
        if self.active {
            let event = format!("App {} {outcome}", operation.label());
            let previous = self.events.back().and_then(|line| line.text.split_once(" ms  ")).map(|(_, detail)| detail);
            if previous != Some(event.as_str()) {
                self.record_breadcrumb(BreadcrumbEvent::App(operation, outcome));
            }
        }
    }

    fn begin_activity(&mut self, operation: Operation) -> Option<Activity> {
        if !self.active {
            return None;
        }
        self.record_operation(operation, Outcome::Started);
        Some(Activity { session: self.session, operation, started: Instant::now() })
    }

    fn finish_activity(&mut self, activity: Activity, outcome: Outcome) {
        if activity.session == self.session {
            self.record_operation(activity.operation, outcome);
            let operation = match activity.operation { Operation::Weather => Timed::Weather, Operation::Updater => Timed::Updater, _ => return };
            let result = match outcome {
                Outcome::Succeeded => ResultKind::Succeeded, Outcome::Unavailable => ResultKind::Unavailable, _ => ResultKind::Failed,
            };
            self.detail(Detail::Timing { operation, result, ms: elapsed_ms(activity.started.elapsed()) });
        }
    }

    fn push(&mut self, line: String) {
        let ms = self.started.map_or(0, |start| elapsed_ms(start.elapsed()));
        self.push_line(Line { text: format!("+{ms} ms  {line}"), breadcrumb: None });
    }

    fn detail(&mut self, detail: Detail) {
        if self.active {
            self.record_breadcrumb(BreadcrumbEvent::Detail(detail));
        }
    }

    fn record_breadcrumb(&mut self, event: BreadcrumbEvent) {
        let ms = self.started.map_or(0, |start| elapsed_ms(start.elapsed()));
        self.note(event);
        self.push_breadcrumb(Breadcrumb { ms, event }, false);
        self.mirror();
    }

    /// Keeps an event in the last moments only: it is sent if this run ends badly.
    fn note(&mut self, event: BreadcrumbEvent) {
        if !self.active || self.next_upload.is_none() { return; }
        let ms = self.started.map_or(0, |start| elapsed_ms(start.elapsed()));
        if self.trail.len() == TRAIL_EVENTS { self.trail.pop_front(); }
        self.trail.push_back(Breadcrumb { ms, event });
    }

    /// Saves the last moments where a crash can't take them.
    fn mirror(&self) {
        if self.next_upload.is_none() { return; }
        let last = Checkpoint { trail: self.trail.iter().copied().collect(), build: self.build, ..self.checkpoint(false) };
        if let Ok(text) = serde_json::to_string(&last) { crash::save(&text); }
    }

    /// A window went down or came back. Several at once (Win+D) count as one.
    fn window(&mut self, restored: bool) {
        let now = self.started.map_or(0, |start| elapsed_ms(start.elapsed()));
        if self.trail.back().is_some_and(|last| now.saturating_sub(last.ms) < 1000
            && matches!(last.event, BreadcrumbEvent::Detail(Detail::Window { restored: r }) if r == restored)) { return; }
        self.note(BreadcrumbEvent::Detail(Detail::Window { restored }));
        self.mirror();
    }

    /// Records the build and its switches, at first and whenever a switch changes.
    fn describe(&mut self, id: u64) {
        let Some(switches) = self.switches else { return };
        let build = Detail::Build(build::Build::current(id, switches));
        if !self.active || self.build.is_some_and(|b| b.event.to_string() == BreadcrumbEvent::Detail(build).to_string()) { return; }
        let ms = self.started.map_or(0, |start| elapsed_ms(start.elapsed()));
        self.build = Some(Breadcrumb { ms, event: BreadcrumbEvent::Detail(build) });
        self.detail(build);
    }

    fn push_breadcrumb(&mut self, breadcrumb: Breadcrumb, previous: bool) {
        // Group nearby failures. Unsupported hardware is an ordinary probe result.
        if self.next_upload.is_some() && matches!(breadcrumb.event,
            BreadcrumbEvent::App(_, Outcome::Failed | Outcome::WindowsError(_) | Outcome::RecoveryNeeded)
            | BreadcrumbEvent::Detail(Detail::Fault(_) | Detail::Panic | Detail::PanicSite { .. }
                | Detail::UiStall { recovered: false, .. } | Detail::GraphicsError(_)
                | Detail::Startup { ready: false, .. } | Detail::Interrupted | Detail::InterruptedRun(_)
                | Detail::BinSlow | Detail::Step(_) | Detail::Crash(_) | Detail::GraphicsRecovery(Recovery::Failed)
                | Detail::PanelBrightness { write: true, ok: false }))
        {
            self.urgent_at.get_or_insert_with(|| Instant::now() + Duration::from_secs(10));
        }
        let prefix = if previous { "Previous " } else { "" };
        self.push_line(Line {
            text: format!("+{} ms  {prefix}{}", breadcrumb.ms, breadcrumb.event),
            breadcrumb: Some(breadcrumb),
        });
        self.checkpoint_dirty = true;
    }

    fn push_line(&mut self, line: Line) {
        if self.events.len() == MAX_EVENTS {
            self.checkpoint_dirty |= self.events.pop_front().is_some_and(|line| line.breadcrumb.is_some());
        }
        self.events.push_back(line);
    }

    fn checkpoint(&self, clean: bool) -> Checkpoint {
        let mut events: Vec<_> = self.in_flight.iter().chain(&self.events).rev()
            .filter_map(|line| line.breadcrumb).take(CHECKPOINT_EVENTS).collect();
        events.reverse();
        Checkpoint { run: self.run, clean, repair: self.repair, events, trail: Vec::new(), build: None }
    }

    fn restore(&mut self, checkpoint: Checkpoint) {
        for entry in checkpoint.events.into_iter().rev().take(CHECKPOINT_EVENTS).rev() {
            self.push_breadcrumb(entry, true);
        }
        if !checkpoint.clean {
            self.detail(checkpoint.run.map_or(Detail::Interrupted, Detail::InterruptedRun));
        }
        self.repair = checkpoint.repair;
    }

    /// Adds how the last run ended and, if that was unexpected, what led up to it.
    fn restore_end(&mut self, previous: &crash::Previous, end: End, crash: Option<crash::Crash>, last: &Checkpoint) {
        if end.unexpected() {
            // Those not sent yet are here already.
            let known: std::collections::HashSet<String> = self.events.iter().map(|line| line.text.clone()).collect();
            for entry in last.build.iter().chain(last.trail.iter().rev().take(TRAIL_EVENTS).rev()) {
                if !known.contains(&format!("+{} ms  Previous {}", entry.ms, entry.event)) {
                    self.push_breadcrumb(*entry, true);
                }
            }
        }
        let mut add = |detail| self.push_breadcrumb(Breadcrumb { ms: previous.uptime, event: BreadcrumbEvent::Detail(detail) }, true);
        if let Some(crash) = crash { add(Detail::Crash(crash)); }
        add(Detail::Ended { end, run: previous.id, uptime: previous.uptime });
        if end.unexpected() { self.detail(Detail::InterruptedRun(previous.id)); }
        self.mirror();
    }

    fn begin_brightness(&mut self, scope: BrightnessScope, displays: usize) -> Option<Probe> {
        if !self.active {
            return None;
        }
        self.probes += 1;
        let probe = Probe { session: self.session, number: self.probes };
        let scope = match scope {
            BrightnessScope::Disabled => "disabled in Settings",
            BrightnessScope::CurrentDisplay => "current display",
            BrightnessScope::AllDisplays => "all displays",
        };
        self.push(format!("Quick Settings brightness #{} requested ({scope}, {displays} display(s), DDC/CI)", probe.number));
        Some(probe)
    }

    fn record(&mut self, probe: Probe, event: BrightnessEvent) {
        // A slow driver can respond after recording stops or a new recording starts.
        if !self.active || probe.session != self.session {
            return;
        }
        let detail = match event {
            BrightnessEvent::Reading(display) => format!("display {display} – querying brightness"),
            BrightnessEvent::Result { display, error: None } => format!("display {display} – brightness control available"),
            BrightnessEvent::Result { display, error: Some(error) } => format!("display {display} – {error}"),
            BrightnessEvent::Finished { sliders, applied: true } => format!("finished with {sliders} slider(s) available"),
            BrightnessEvent::Finished { applied: false, .. } => "finished after a newer Quick Settings request".to_string(),
        };
        self.push(format!("Quick Settings brightness #{} {detail}", probe.number));
    }

    fn report(&self) -> Option<String> {
        self.started?;
        if self.events.is_empty() && self.last_report.is_some() {
            return self.last_report.clone();
        }
        let build = self.windows_build.map_or_else(|| "unavailable".to_string(), |n| n.to_string());
        let mut text = format!("Not Another Dock {} support log\r\nWindows build {build}\r\n", env!("CARGO_PKG_VERSION"));
        if let Some(id) = self.run {
            let source = if self.maintainer { "maintainer" } else { "standard" };
            text.push_str(&format!("Session {:032x} source={source}\r\n", u128::from_be_bytes(id)));
        }
        text.push_str("\r\n");
        if self.events.is_empty() {
            text.push_str("Reproduce the issue in Not Another Dock while recording to collect app diagnostics.\r\n");
        } else {
            for line in &self.events {
                text.push_str(&line.text);
                text.push_str("\r\n");
            }
        }
        Some(text)
    }
}

static RECORDING: LazyLock<Mutex<Recording>> = LazyLock::new(|| Mutex::new(Recording::default()));

pub fn status() -> (bool, bool, Delivery) {
    RECORDING.lock().map(|log| {
        let has_report = if log.next_upload.is_some() {
            !log.events.is_empty() || log.last_report.is_some()
        } else {
            log.started.is_some()
        };
        (log.active, has_report, log.delivery)
    }).unwrap_or_default()
}

fn consent_path() -> std::path::PathBuf {
    crate::config::config_dir().join("diagnostics-opt-in")
}

fn checkpoint_path() -> std::path::PathBuf {
    crate::config::config_dir().join("diagnostics-checkpoint.json")
}

fn read_checkpoint(path: &std::path::Path) -> Option<Checkpoint> {
    let mut bytes = Vec::new();
    std::fs::File::open(path).ok()?.take(CHECKPOINT_BYTES + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > CHECKPOINT_BYTES {
        return None;
    }
    serde_json::from_slice(&bytes).ok()
}

fn persist(log: &mut Recording, clean: bool) {
    if log.next_upload.is_some() && (log.checkpoint_dirty || clean)
        && let Ok(text) = serde_json::to_string(&log.checkpoint(clean))
        && crate::config::write_atomic(&checkpoint_path(), &text, false).is_ok()
    {
        log.checkpoint_dirty = false;
        log.mirror();
    }
}

fn save_consent(path: &std::path::Path, enabled: bool) -> std::io::Result<()> {
    if enabled {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::File::create_new(path).map(drop)
    } else {
        match std::fs::remove_file(path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            result => result,
        }
    }
}

pub fn resume() {
    if delivery_available() && consent_path().is_file() && let Ok(mut log) = RECORDING.lock() {
        log.start(windows_build(), Some(Instant::now()));
        let saved = read_checkpoint(&checkpoint_path());
        // An older version may have run since: then its notes are the latest, not these.
        let previous = crash::open(log.run).filter(|p| saved.as_ref().is_none_or(|s| s.run == Some(p.id)));
        if let Some(previous) = previous {
            restore_run(&mut log, previous, saved);
        } else if let Some(saved) = saved {
            log.restore(saved);
        }
        // Capture short-lived sessions before the normal five-minute cadence.
        log.next_upload = Some(Instant::now() + Duration::from_secs(30));
        log.checkpoint_dirty = true;
        persist(&mut log, false);
    } else if delivery_available() {
        let _ = save_consent(&checkpoint_path(), false);
        crash::forget();
    }
}

/// Brings back what the last run left: its unsent events, how it ended and, if that was
/// unexpected, its last moments.
fn restore_run(log: &mut Recording, previous: crash::Previous, saved: Option<Checkpoint>) {
    let mut last = previous.text.as_deref().and_then(|text| serde_json::from_str::<Checkpoint>(text).ok())
        .or(saved).unwrap_or(Checkpoint { run: None, clean: true, repair: false, events: vec![], trail: vec![], build: None });
    // `restore_end` says how it ended.
    last.clean = true;
    let (trail, build) = (std::mem::take(&mut last.trail), last.build.take());
    log.restore(last);
    let last = Checkpoint { run: None, clean: true, repair: false, events: vec![], trail, build };
    let booted = crash::booted();
    if let Some(end) = previous.end(false, booted).filter(|end| *end != End::Freeze) {
        log.restore_end(&previous, end, previous.crash, &last);
        return;
    }
    // Only Windows' log can still tell a crash. It may be writing it at this moment.
    let session = log.session;
    let _ = std::thread::Builder::new().name("Last run".into()).spawn(move || {
        let logged = [0, 5, 10].into_iter().find_map(|wait| {
            std::thread::sleep(Duration::from_secs(wait));
            crash::windows_log(&previous)
        });
        let end = previous.end(logged.is_some(), booted).unwrap_or(End::Unknown);
        if let Ok(mut log) = RECORDING.lock() && log.active && log.session == session {
            log.restore_end(&previous, end, logged, &last);
            persist(&mut log, false);
        }
    });
}

pub fn toggle() -> std::io::Result<()> {
    let mut log = RECORDING.lock().map_err(|_| std::io::Error::other("Diagnostics are unavailable"))?;
    if delivery_available() {
        let enabled = !log.active;
        if enabled {
            save_consent(&checkpoint_path(), false)?;
        }
        save_consent(&consent_path(), enabled)?;
        if enabled {
            let switches = log.switches;
            log.start(windows_build(), Some(Instant::now()));
            log.switches = switches;
            crash::forget();
            let _ = crash::open(log.run);
            log.checkpoint_dirty = true;
            persist(&mut log, false);
        } else {
            log.discard();
            crash::forget();
            save_consent(&checkpoint_path(), false)?;
        }
    } else if log.active {
        log.active = false;
    } else {
        log.start(windows_build(), None);
    }
    Ok(())
}

// Older relays reject the entire batch on an unknown detail. Retry only
// their known subset on a schema rejection, never on transport failure.
fn legacy_omits(line: &str) -> bool {
    line.starts_with("Session ") || line.split_once("Detail ").is_some_and(|(_,event)| {
        ["runtime panic ", "memory ", "user-report ", "fault ", "previous-session interrupted session=",
            "build ", "ended ", "crash ", "window "]
            .iter().any(|prefix| event.starts_with(prefix)) ||
        matches!(event, "runtime panic" | "recycle-bin slow")
            || event.starts_with("ui ") || event.starts_with("panel-brightness ")
    })
}

fn legacy_report(report: &str) -> Option<String> {
    let mut filtered = String::new();
    let mut has_event = false;
    let mut changed = false;
    for line in report.lines() {
        if legacy_omits(line) {
            changed = true;
            continue;
        }
        has_event |= line.starts_with('+');
        filtered.push_str(line);
        filtered.push_str("\r\n");
    }
    (changed && has_event).then_some(filtered)
}

#[test]
fn legacy_retry_keeps_old_events_only() {
    let original = "title\r\nbuild\r\n\r\n+1 ms  Detail runtime panic\r\n+2 ms  App weather started\r\n";
    let old = legacy_report(original).unwrap();
    assert!(old.ends_with("+2 ms  App weather started\r\n"));
    assert!(!old.contains("panic"));
    assert!(legacy_report(&old).is_none());
    assert!(legacy_report("+1 ms  Previous Detail recycle-bin slow\r\n").is_none());
}

pub fn tick(controller: windows::Win32::Foundation::HWND) {
    let Some(url) = ENDPOINT.filter(|_| delivery_available()) else { return };
    let Ok(mut log) = RECORDING.lock() else { return };
    persist(&mut log, false);
    let Some((session, report)) = log.begin_upload(Instant::now()) else { return };
    let controller = controller.0 as isize;
    let worker = std::thread::Builder::new().name("diagnostics-delivery".into()).spawn(move || {
        use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
        use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
        if !RECORDING.lock().is_ok_and(|log| log.session == session && log.delivery == Delivery::Sending) {
            return;
        }
        let mut legacy = false;
        let sent = match crate::net::post_support_log(url, &report) {
            Ok(()) => true,
            Err(e) if e == "the server answered 400" => legacy_report(&report).is_some_and(|old| {
                legacy = true;
                RECORDING.lock().is_ok_and(|log| log.session == session && log.delivery == Delivery::Sending)
                    && crate::net::post_support_log(url, &old).is_ok()
            }),
            Err(_) => false,
        };
        if let Ok(mut log) = RECORDING.lock() {
            if sent && legacy { log.partial_upload(session, Instant::now()); }
            else { log.finish_upload(session, sent, Instant::now()); }
            persist(&mut log, false);
        }
        if controller != 0 {
            unsafe { let _ = PostMessageW(HWND(controller as *mut _), WM_APP_DELIVERY, WPARAM(0), LPARAM(0)); }
        }
    });
    if worker.is_err() {
        log.finish_upload(session, false, Instant::now());
    }
}

pub fn shutdown(end: End) {
    if let Ok(mut log) = RECORDING.lock() {
        persist(&mut log, true);
        crash::ending(end);
        // The delivery thread can still finish, but must not rewrite a clean checkpoint.
        log.discard();
    }
}

pub fn active() -> bool {
    RECORDING.lock().is_ok_and(|log| log.active)
}

/// Record only bounded event types. Never collect panic text, paths or stack frames.
fn checkpoint_event(event: Detail) {
    if let Ok(mut log) = RECORDING.try_lock() && log.active {
        if matches!(event, Detail::Panic | Detail::PanicSite { .. } | Detail::UiStall { .. })
            && let Some(value) = Memory::sample() {
            log.detail(Detail::Memory(value));
        }
        log.detail(event);
        persist(&mut log, false);
    }
}

pub fn panel_brightness(write: bool, ok: bool) {
    if let Ok(mut log) = RECORDING.try_lock() { log.detail(Detail::PanelBrightness { write, ok }); }
}

/// A window was minimized, or came back.
pub fn window(restored: bool) {
    if let Ok(mut log) = RECORDING.try_lock() { log.window(restored); }
}

/// Which effects and widgets are on: for the report's line about the build.
pub fn configured(cfg: &crate::config::Config) {
    let switches = build::switches(cfg);
    if let Ok(mut log) = RECORDING.lock() { log.switches = Some(switches); }
}

/// Notes crashes and panics for the next start.
pub fn install_crash_notes() {
    crash::watch();
    install_panic_hook();
}

fn install_panic_hook() {
    let ui = std::thread::current().id();
    let original = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        checkpoint_event(info.location().map_or(Detail::Panic, |at| Detail::PanicSite {
            site: health::site(at.file()), line: at.line(), column: at.column(), ui: std::thread::current().id() == ui,
        }));
        crash::panicked();
        original(info);
    }));
}

pub fn monitor(controller: windows::Win32::Foundation::HWND) {
    let raw = controller.0 as isize;
    let _ = std::thread::Builder::new().name("Dock responsiveness".into()).spawn(move || {
        use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};
        let hwnd = HWND(raw as _);
        let mut stall = None;
        let mut bin_reported = false;
        if active() {
            let id = build::program_id();
            if let Ok(mut log) = RECORDING.lock() { log.describe(id); }
        }
        loop {
            std::thread::sleep(Duration::from_secs(5));
            if !unsafe { IsWindow(hwnd) }.as_bool() { break; }
            if !active() { stall = None; bin_reported = false; continue; }
            let id = build::program_id();
            if let Ok(mut log) = RECORDING.try_lock() && log.active {
                crash::alive();
                crash::stalled(stall.is_some());
                log.describe(id);
                log.sample_memory(Instant::now());
            }
            let slow = crate::filedrop::bin_slow();
            if slow && !bin_reported { checkpoint_event(Detail::BinSlow); }
            bin_reported = slow;
            let start = Instant::now();
            let ok = unsafe {
                SendMessageTimeoutW(hwnd, WM_NULL, WPARAM(0), LPARAM(0), SMTO_BLOCK, 5000, None).0 != 0
            };
            if ok {
                if let Some(at) = stall.take() {
                    checkpoint_event(Detail::UiStall { ms: elapsed_ms(start.saturating_duration_since(at)), recovered: true });
                }
            } else if start.elapsed() >= Duration::from_secs(4) && stall.is_none() {
                stall = Some(start);
                if let Ok(_log) = RECORDING.try_lock() { crash::stalled(true); }
                checkpoint_event(Detail::UiStall { ms: elapsed_ms(start.elapsed()), recovered: false });
            }
            if stall.is_some() {
                // The controller timer cannot deliver while its message loop is stuck.
                tick(hwnd);
            }
        }
    });
}

pub fn startup(started: Instant, ready: bool) {
    if let Ok(mut log) = RECORDING.lock() {
        log.detail(Detail::Startup { ready, ms: elapsed_ms(started.elapsed()) });
        if std::mem::take(&mut log.repair) {
            log.detail(Detail::GraphicsRecovery(if ready { Recovery::Succeeded } else { Recovery::Failed }));
        }
        persist(&mut log, false);
    }
}

pub fn capabilities(monitors: usize, hdr: Option<bool>, audio: bool) {
    if let Ok(mut log) = RECORDING.lock() {
        log.detail(Detail::Capabilities { monitors: monitors.min(u16::MAX as usize) as u16, hdr, audio });
    }
}

pub fn graphics_error(code: u32) {
    if let Ok(mut log) = RECORDING.lock() {
        log.detail(Detail::GraphicsError(code));
    }
}

pub fn graphics_recovery(recovery: Recovery) {
    if let Ok(mut log) = RECORDING.lock() {
        if recovery == Recovery::Restarting && log.active {
            log.repair = true;
        }
        log.detail(Detail::GraphicsRecovery(recovery));
        persist(&mut log, false);
    }
}

pub(crate) fn record_network(activity: Option<&Activity>, step: NetworkStep, duration: Duration, status: Option<u16>, failure: Option<crate::net::Failure>) {
    if let Some(activity) = activity && let Ok(mut log) = RECORDING.lock() && log.session == activity.session {
        log.detail(Detail::Network { step, ms: elapsed_ms(duration), status, failure });
    }
}

pub fn step_issue(activity: Option<&Activity>, issue: StepIssue) {
    if let Some(activity) = activity && let Ok(mut log) = RECORDING.lock() && log.session == activity.session {
        log.detail(Detail::Step(issue));
    }
}

pub fn report() -> Option<String> {
    RECORDING.lock().ok()?.report()
}

pub fn discard() {
    if let Ok(mut log) = RECORDING.lock() && log.active && log.next_upload.is_none() {
        log.discard();
    }
}

pub fn record_operation(operation: Operation, outcome: Outcome) {
    if let Ok(mut log) = RECORDING.lock() {
        log.record_operation(operation, outcome);
    }
}

pub fn begin_activity(operation: Operation) -> Option<Activity> {
    RECORDING.lock().ok()?.begin_activity(operation)
}

pub fn finish_activity(activity: Option<Activity>, outcome: Outcome) {
    if let Some(activity) = activity && let Ok(mut log) = RECORDING.lock() {
        log.finish_activity(activity, outcome);
    }
}

pub fn begin_brightness(scope: BrightnessScope, displays: usize) -> Option<Probe> {
    RECORDING.lock().ok()?.begin_brightness(scope, displays)
}

pub fn record_brightness(probe: Option<Probe>, event: BrightnessEvent) {
    if let Some(probe) = probe && let Ok(mut log) = RECORDING.lock() {
        log.record(probe, event);
    }
}

fn windows_build() -> Option<u32> {
    use windows::Win32::System::Registry::*;
    use windows::core::w;
    let mut value = [0u16; 16];
    let mut bytes = std::mem::size_of_val(&value) as u32;
    unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion"),
            w!("CurrentBuildNumber"),
            RRF_RT_REG_SZ,
            None,
            Some(value.as_mut_ptr().cast()),
            Some(&mut bytes),
        ).ok().ok()?;
    }
    let end = value.iter().position(|&c| c == 0)?;
    String::from_utf16(&value[..end]).ok()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_rotate_session_and_link_interrupted_run() {
        let mut log = Recording::default();
        log.start(None, None);
        log.detail(Detail::Panic);
        let report = log.report().unwrap();
        let session = report.lines().find_map(|s| s.strip_prefix("Session ")).unwrap();
        assert_eq!(session.split_whitespace().next().unwrap().len(), 32);
        let previous = log.checkpoint(false);
        log.start(None, None);
        log.restore(previous);
        let next = log.report().unwrap();
        assert!(!next.contains(&format!("Session {session}")));
        assert!(next.contains(&format!("interrupted session={}", &session[..32])));
    }

    #[test]
    fn fixed_runtime_events_are_opt_in_and_recoverable() {
        let mut log = Recording::default();
        log.detail(Detail::Panic);
        assert!(log.events.is_empty());
        log.start(Some(26300), None);
        log.detail(Detail::UiStall { ms: 5000, recovered: false });
        log.detail(Detail::Panic);
        let previous = log.checkpoint(false);
        log.start(Some(26300), None);
        log.restore(previous);
        let report = log.report().unwrap();
        assert!(report.contains("Previous Detail ui unresponsive duration=5000ms"));
        assert!(report.contains("Previous Detail runtime panic"));
    }

    #[test]
    fn checkpoint_keeps_only_bounded_typed_unsent_details_across_restart() {
        let now = Instant::now();
        let mut log = Recording::default();
        log.start(None, Some(now));
        for code in 0..=CHECKPOINT_EVENTS as u32 {
            log.detail(Detail::GraphicsError(code));
        }
        log.record_operation(Operation::Settings, Outcome::Succeeded);
        let (session, detailed_report) = log.begin_upload(now + UPLOAD_INTERVAL).unwrap();
        assert!(detailed_report.contains("App settings succeeded"));
        let json = serde_json::to_string(&log.checkpoint(false)).unwrap();
        let decoded: Checkpoint = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.events.len(), CHECKPOINT_EVENTS);
        let mut restarted = Recording::default();
        restarted.start(None, Some(now));
        restarted.restore(decoded);
        let report = restarted.report().unwrap();
        assert!(report.contains("Previous Detail graphics error=0x00000002"));
        assert!(report.contains("Detail previous-session interrupted"));
        assert!(!report.contains("error=0x00000001"));
        assert!(report.contains("Previous App settings succeeded"));
        assert!(serde_json::from_str::<Checkpoint>(&json.replace("GraphicsError", "Alice")).is_err());
        log.finish_upload(session, true, now + UPLOAD_INTERVAL);
        assert!(log.checkpoint(false).events.is_empty());
    }

    #[test]
    fn tracked_network_timeout_formats_only_stage_and_numeric_fields() {
        let event = Detail::Network {
            step: NetworkStep::WeatherForecast,
            ms: 175,
            status: None,
            failure: Some(crate::net::Failure::Windows(crate::net::Phase::Receive, 0x80072EE2)),
        };
        assert_eq!(event.to_string(), "network weather-forecast duration=175ms http=none result=receive-timeout code=0x80072EE2");
    }

    #[test]
    fn automatic_delivery_drains_only_sent_events_and_retries_failures() {
        let now = Instant::now();
        let mut log = Recording::default();
        log.start(Some(26300), Some(now));
        assert!(log.begin_upload(now + UPLOAD_INTERVAL).is_none());
        log.record_operation(Operation::Updater, Outcome::Succeeded);
        assert!(log.begin_upload(now).is_none());
        let due = now + UPLOAD_INTERVAL;
        let (session, first) = log.begin_upload(due).unwrap();
        assert!(first.contains("updater"));
        log.record_operation(Operation::Graphics, Outcome::RecoveryNeeded);
        assert!(log.begin_upload(due).is_none());
        log.finish_upload(session, true, due);
        let retry = due + UPLOAD_INTERVAL;
        let (_, second) = log.begin_upload(retry).unwrap();
        assert!(second.contains("graphics"));
        assert!(!second.contains("updater"));
        log.finish_upload(session, false, retry);
        assert!(log.begin_upload(retry).is_none());
        assert!(log.begin_upload(retry + UPLOAD_INTERVAL).unwrap().1.contains("graphics"));
    }

    #[test]
    fn opting_out_discards_pending_events_and_ignores_in_flight_completion() {
        let now = Instant::now();
        let mut log = Recording::default();
        log.start(None, Some(now));
        log.record_operation(Operation::Updater, Outcome::Succeeded);
        let (old, _) = log.begin_upload(now + UPLOAD_INTERVAL).unwrap();
        log.discard();
        assert!(log.report().is_none());
        log.start(None, Some(now));
        log.finish_upload(old, false, now);
        assert_eq!(log.delivery, Delivery::Idle);
        assert!(log.begin_upload(now + UPLOAD_INTERVAL).is_none());
    }

    #[test]
    fn app_events_require_consent_and_discard_blocks_upload_and_late_completions() {
        let mut log = Recording::default();
        assert!(log.begin_activity(Operation::Weather).is_none());
        log.record_operation(Operation::Graphics, Outcome::Failed);
        assert!(log.report().is_none());

        log.start(None, Some(Instant::now()));
        let unfinished = log.begin_activity(Operation::Weather).unwrap();
        log.discard();
        assert!(log.report().is_none());

        log.start(None, Some(Instant::now()));
        log.finish_activity(unfinished, Outcome::Failed);
        log.record_operation(Operation::Graphics, Outcome::WindowsError(0x887A0007));
        let report = log.report().unwrap();
        assert!(!report.contains("weather"));
        assert!(report.contains("App graphics failed (0x887A0007)"));
    }

    #[test]
    fn local_recording_can_be_copied_without_ever_preparing_delivery() {
        let mut log = Recording::default();
        log.start(Some(26300), None);
        log.begin_brightness(BrightnessScope::AllDisplays, 1).unwrap();
        assert!(log.begin_upload(Instant::now() + UPLOAD_INTERVAL).is_none());
        log.active = false;
        assert!(log.report().unwrap().contains("all displays"));
    }

    #[test]
    fn consent_survives_new_recordings_until_the_marker_is_removed() {
        let path = std::env::temp_dir().join(format!("harbor-diagnostics-consent-{}", std::process::id()));
        save_consent(&path, false).unwrap();
        assert!(!path.is_file());
        save_consent(&path, true).unwrap();
        let mut restarted = Recording::default();
        if path.is_file() {
            restarted.start(None, Some(Instant::now()));
        }
        assert!(restarted.active);
        assert!(restarted.next_upload.is_some());
        save_consent(&path, false).unwrap();
        assert!(!path.is_file());
    }

    #[test]
    fn recording_requires_consent_and_rejects_late_probe_results() {
        let mut log = Recording::default();
        assert!(log.begin_brightness(BrightnessScope::AllDisplays, 1).is_none());
        assert!(log.report().is_none());

        log.start(Some(26300), None);
        let first = log.begin_brightness(BrightnessScope::AllDisplays, 1).unwrap();
        log.record(first, BrightnessEvent::Reading(1));
        log.active = false;
        log.record(first, BrightnessEvent::Finished { sliders: 1, applied: true });
        assert!(!log.report().unwrap().contains("1 slider"));

        log.start(Some(26300), None);
        log.record(first, BrightnessEvent::Reading(9));
        let current = log.begin_brightness(BrightnessScope::Disabled, 0).unwrap();
        log.record(current, BrightnessEvent::Finished { sliders: 0, applied: true });
        let report = log.report().unwrap();
        assert!(report.contains("disabled in Settings"));
        assert!(report.contains("Windows build 26300"));
        assert!(!report.contains("display 9"));
    }

    #[test]
    fn report_keeps_recent_results_with_numeric_errors() {
        let mut log = Recording::default();
        log.start(None, None);
        let probe = log.begin_brightness(BrightnessScope::CurrentDisplay, 1).unwrap();
        for display in 1..=MAX_EVENTS + 1 {
            log.record(probe, BrightnessEvent::Result { display, error: Some(BrightnessError::Read(0xC0262582)) });
        }
        let report = log.report().unwrap();
        assert_eq!(report.matches("GetMonitorBrightness").count(), MAX_EVENTS);
        assert!(report.contains("display 2"));
        assert!(!report.contains("display 1 –"));
        assert!(report.contains("0xC0262582"));
    }
}

#[test]
fn partial_delivery_retries_only_omitted_details_after_restart() {
    let start = Instant::now();
    let mut log = Recording::default();
    log.start(None,Some(start));
    log.detail(Detail::Panic);
    log.record_operation(Operation::Settings,Outcome::Succeeded);
    let (session,report) = log.begin_upload(start + UPLOAD_INTERVAL).unwrap();
    assert!(!legacy_report(&report).unwrap().contains("runtime panic"));
    for _ in 0..CHECKPOINT_EVENTS { log.detail(Detail::Interrupted); }
    log.partial_upload(session,start + UPLOAD_INTERVAL);
    assert_eq!(log.delivery,Delivery::Partial);
    let mut restarted = Recording::default();
    restarted.start(None,Some(start));
    restarted.restore(log.checkpoint(true));
    let (_,retry) = restarted.begin_upload(start + UPLOAD_INTERVAL).unwrap();
    assert!(retry.contains("runtime panic"));
    assert!(!retry.contains("settings succeeded"));
}
