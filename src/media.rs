//! What's playing: the song, the artist, the album art and whether it's playing, from whichever
//! app Windows says is playing (Spotify, a browser, Apple Music, VLC…), and its play/pause,
//! next and previous buttons. The same source as Windows' own media controls.
//!
//! Nothing is asked over and over: Windows tells us when the playing app, the song or play/pause
//! changes (on threads of its own), the new state is kept here, and the dock is told to show it.

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use windows::Foundation::{EventRegistrationToken, TypedEventHandler};
use windows::Graphics::Imaging::*;
use windows::Media::Control::*;
use windows::Storage::Streams::IRandomAccessStream;
use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;
use windows::core::*;

/// Posted to the controller window when what's playing changed.
pub const WM_APP_MEDIA: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 29;

/// Album art: BGRA pixels (premultiplied), width, height.
pub type Art = Arc<(Vec<u8>, u32, u32)>;

#[derive(Clone, Default)]
pub struct Now {
    pub source: usize,
    pub sources: usize,
    pub(crate) session: Option<GlobalSystemMediaTransportControlsSession>,
    pub title: String,
    pub artist: String,
    /// The app playing it (as Windows names it: "Spotify.exe", a Store app's ID…).
    pub app: String,
    pub playing: bool,
    pub can_prev: bool,
    pub can_next: bool,
    /// The app says it can jump to another point in the song (the bar can be dragged).
    pub can_seek: bool,
    pub can_toggle: bool,
    pub art: Option<Art>,
    /// The logo of the app playing it.
    pub app_icon: Option<Art>,
    /// Where the song was (seconds) at `at`, and how long it is (0: the app doesn't say).
    pub position: f64,
    pub length: f64,
    pub at: Option<std::time::Instant>,
}

impl Now {
    /// How far through the song it is now (0-1), and the seconds left; None if the app
    /// doesn't say how long the song is.
    pub fn progress(&self) -> Option<(f32, f32)> {
        if self.length < 1.0 {
            return None;
        }
        let moved = if self.playing { self.at.map_or(0.0, |t| t.elapsed().as_secs_f64()) } else { 0.0 };
        let pos = (self.position + moved).clamp(0.0, self.length);
        Some(((pos / self.length) as f32, (self.length - pos) as f32))
    }

    /// What the dock draws, as text (it's drawn again only when this changes).
    pub fn key(&self) -> String {
        format!(
            "{}|{}|{}|{}{}{}|{}",
            self.title,
            self.artist,
            self.playing,
            self.can_prev,
            self.can_next,
            self.can_toggle,
            self.art.as_ref().map_or(0, |a| Arc::as_ptr(a) as usize)
        )
    }
}

static NOW: Mutex<Option<Now>> = Mutex::new(None);
static NOTIFY: AtomicIsize = AtomicIsize::new(0);
static REFRESH: std::sync::OnceLock<std::sync::mpsc::SyncSender<()>> = std::sync::OnceLock::new();
type Session = GlobalSystemMediaTransportControlsSession;
type Manager = GlobalSystemMediaTransportControlsSessionManager;
type Watch = (Session, [EventRegistrationToken; 3]);

fn refresh_queue() -> (std::sync::mpsc::SyncSender<()>, std::sync::mpsc::Receiver<()>) {
    // A wakeup reads the player's latest state, so one pending wakeup is enough.
    std::sync::mpsc::sync_channel(1)
}

fn request_refresh() {
    if let Some(tx) = REFRESH.get() { let _ = tx.try_send(()); }
}

#[test]
fn event_burst_leaves_one_refresh_for_the_final_song() {
    use std::sync::{Arc, atomic::AtomicUsize};
    let (tx, rx) = refresh_queue();
    let song = Arc::new(AtomicUsize::new(0));
    let state = song.clone();
    let (release, blocked) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        blocked.recv().unwrap();
        rx.recv().unwrap();
        assert!(rx.try_recv().is_err());
        state.load(Ordering::Acquire)
    });
    for i in 1..=10_000 {
        song.store(i, Ordering::Release);
        assert_eq!(tx.try_send(()).is_ok(), i == 1);
    }
    release.send(()).unwrap();
    assert_eq!(reader.join().unwrap(), 10_000);
}

// Release every acquired token if a later registration fails.
fn subscribe<const N: usize, T>(mut add: impl FnMut(usize) -> Result<T>, mut remove: impl FnMut(usize,T)) -> Result<[T;N]> {
    let mut tokens = Vec::with_capacity(N);
    for i in 0..N {
        match add(i) {
            Ok(t) => tokens.push(t),
            Err(e) => {
                for (n,t) in tokens.into_iter().enumerate() { remove(n,t); }
                return Err(e)
            }
        }
    }
    tokens.try_into().map_err(|_| Error::from(E_FAIL))
}

#[test]
fn failed_media_registration_unwinds_each_token() {
    for fail in 0..3 {
        let mut released=vec![];
        let r=subscribe::<3,_>(|i| if i==fail {Err(Error::from(E_FAIL))} else {Ok(i)}, |_, t| released.push(t));
        assert!(r.is_err());
        assert_eq!(released,(0..fail).collect::<Vec<_>>());
    }
    assert_eq!(subscribe::<3,_>(Ok,|_,_|panic!()).unwrap(),[0,1,2]);
}

/// The art last read, which song it's for, and when that song was first seen (its art is read
/// again for a few seconds after that, then kept).
static ART: Mutex<Option<(String, Art, std::time::Instant)>> = Mutex::new(None);

/// What's playing now, if anything.
pub fn current() -> Option<Now> {
    NOW.lock().ok().and_then(|n| n.clone())
}

/// Starts listening (once); `notify` gets `WM_APP_MEDIA` when something changes.
pub fn start(notify: HWND) {
    NOTIFY.store(notify.0 as isize, Ordering::Relaxed);
    REFRESH.get_or_init(|| {
        let (tx, rx) = refresh_queue();
        std::thread::spawn(move || media_worker(rx));
        tx
    });
    request_refresh();
}

fn connect() -> Result<Manager> {
    let m = Manager::RequestAsync()?.get()?;
    let _tokens = subscribe::<2,_>(|i| match i {
        0 => m.CurrentSessionChanged(&TypedEventHandler::new(|_,_| { request_refresh(); Ok(()) })),
        _ => m.SessionsChanged(&TypedEventHandler::new(|_,_| { request_refresh(); Ok(()) })),
    }, |i, t| {
        if i == 0 { let _ = m.RemoveCurrentSessionChanged(t); }
        else { let _ = m.RemoveSessionsChanged(t); }
    })?;
    Ok(m)
}

fn media_worker(rx: std::sync::mpsc::Receiver<()>) {
    use std::time::{Duration,Instant};
    use windows::Win32::System::Com::*;
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let mut delay=1;
    let manager=loop {
        if let Ok(m)=connect() {break m;}
        std::thread::sleep(Duration::from_secs(delay));
        delay=(delay*2).min(60);
    };
    let mut watched=None;
    let mut song=None;
    let mut retries=std::collections::VecDeque::new();
    let mut subscription_delay=1;
    let mut poll_until=Instant::now();
    loop {
        let subscribed=look(&manager,&mut watched);
        let now=Instant::now();
        let state=current();
        let next=state.as_ref().map(|n| (n.app.clone(),n.title.clone(),n.artist.clone()));
        if song!=next {
            song=next;
            retries.clear();
            if song.is_some() {
                retries.extend([400,1200,4200].map(|ms| now+Duration::from_millis(ms)));
                poll_until=now+Duration::from_secs(600);
            }
        }
        while retries.front().is_some_and(|t| *t<=now) {retries.pop_front();}
        let mut wait=retries.front().map(|t| *t-now);
        if !subscribed {
            let backoff=Duration::from_secs(subscription_delay);
            wait=Some(wait.map_or(backoff,|d| d.min(backoff)));
            subscription_delay=(subscription_delay*2).min(60);
        } else {subscription_delay=1;}
        if now<poll_until && state.is_some_and(|n| n.playing && n.length<1.0) {
            wait=Some(wait.unwrap_or(Duration::from_secs(2)).min(Duration::from_secs(2)));
        }
        if let Some(timeout)=wait {
            if matches!(rx.recv_timeout(timeout),Err(std::sync::mpsc::RecvTimeoutError::Disconnected)){break;}
        } else if rx.recv().is_err(){break;}
    }
}

/// Something a widget shows changed (from another thread): the docks draw their widgets again.
pub fn poke() {
    notify();
}

fn notify() {
    let h = NOTIFY.load(Ordering::Relaxed);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(HWND(h as *mut _), WM_APP_MEDIA, WPARAM(0), LPARAM(0));
        }
    }
}

/// Reads what's playing now and tells the dock.
static KEEP_PAUSED: AtomicBool = AtomicBool::new(false);

pub fn keep_paused(enabled: bool) {
    if KEEP_PAUSED.swap(enabled, Ordering::AcqRel) != enabled {
        request_refresh();
    }
}

static MANUAL_SOURCE: AtomicBool = AtomicBool::new(false);
static WHEEL: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0);

fn choose_source(n: usize, manual: Option<usize>, current: usize, steps:i32) -> usize {
    crate::widgets::pages::scrolled(manual.unwrap_or(current), n, steps)
}

pub fn scroll(steps: i32) {
    WHEEL.fetch_add(steps, Ordering::Relaxed);
    request_refresh();
}

fn filter_sessions<T: PartialEq>(sessions: &mut Vec<T>, active: &[T], manual: Option<&T>, keep: bool) {
    if !active.is_empty() {
        sessions.retain(|s| active.contains(s) || (keep && manual == Some(s)));
    }
}

#[test]
fn selected_paused_player_stays_addressable_while_another_plays() {
    let mut sessions = vec!["browser","music","video"];
    filter_sessions(&mut sessions,&["browser"],Some(&"music"),true);
    assert_eq!(sessions,["browser","music"]);
    filter_sessions(&mut sessions,&["browser"],Some(&"music"),false);
    assert_eq!(sessions,["browser"]);
}

fn look(manager: &Manager, watched: &mut Option<Watch>) -> bool {
    let system = manager.GetCurrentSession().ok();
    let mut sessions: Vec<_> = manager.GetSessions().ok().map(|v|v.into_iter().collect()).unwrap_or_default();
    let playing = |s:&GlobalSystemMediaTransportControlsSession| s.GetPlaybackInfo().and_then(|i|i.PlaybackStatus()).ok()
        == Some(GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing);
    let active: Vec<_> = sessions.iter().filter(|s|playing(s)).cloned().collect();
    let manual = current().and_then(|n| n.session).filter(|_| MANUAL_SOURCE.load(Ordering::Relaxed));
    filter_sessions(&mut sessions,&active,manual.as_ref(),KEEP_PAUSED.load(Ordering::Acquire));
    let index = |s:&GlobalSystemMediaTransportControlsSession| sessions.iter().position(|other|other==s).or_else(||{
        let id=s.SourceAppUserModelId().ok()?;
        sessions.iter().position(|other|other.SourceAppUserModelId().ok().as_ref()==Some(&id))
    });
    let current_index = system.as_ref().and_then(index).unwrap_or(0);
    let selected = manual.as_ref().and_then(|s| sessions.iter().position(|other| other == s));
    let steps = WHEEL.swap(0,Ordering::Relaxed);
    let source = choose_source(sessions.len(), selected, current_index, steps);
    MANUAL_SOURCE.store(selected.is_some() || (sessions.len()>1 && steps!=0), Ordering::Relaxed);
    let session = sessions.get(source).cloned().or(system);
    let subscribed=watch(watched,session.as_ref()).is_ok();
    // A player can briefly withhold metadata while toggling playback.
    // Keep its existing tile until the next event for this same session.
    let now = session.and_then(|s| {
        let fresh = read(&s).ok().filter(|n| !n.title.trim().is_empty());
        fresh.or_else(|| current().filter(|n| n.session.as_ref() == Some(&s)))
    }).map(|mut n| {
        n.source=source; n.sources=sessions.len().max(1); n
    });
    let mut now = now;
    if let Ok(mut n) = NOW.lock() {
        // Some apps (Zen, Firefox) go back to saying a song is 0 s long, e.g. after pause and
        // play: keep what they said before for the same song, moved on to where it is now.
        if let (Some(new), Some(old)) = (now.as_mut(), n.as_ref()) {
            let same = new.app == old.app && new.title == old.title && new.artist == old.artist;
            if same && new.length < 1.0 {
                if let Some((at, _)) = old.progress() {
                    new.length = old.length;
                    new.position = at as f64 * old.length;
                    new.at = Some(std::time::Instant::now());
                }
            }
        }
        n.clone_from(&now);
    }
    notify();
    subscribed
}

fn remove_token(s: &Session, i: usize, t: EventRegistrationToken) {
    let _ = match i {
        0 => s.RemoveMediaPropertiesChanged(t),
        1 => s.RemovePlaybackInfoChanged(t),
        _ => s.RemoveTimelinePropertiesChanged(t),
    };
}

fn watch(w: &mut Option<Watch>, session: Option<&Session>) -> Result<()> {
    if w.as_ref().map(|x| &x.0) == session {return Ok(());}
    if let Some((old,tokens))=w.take() {
        for (i,t) in tokens.into_iter().enumerate() {remove_token(&old,i,t);}
    }
    let Some(s)=session else {return Ok(())};
    let tokens=subscribe(|i| match i {
        0 => s.MediaPropertiesChanged(&TypedEventHandler::new(|_,_| {request_refresh(); Ok(())})),
        1 => s.PlaybackInfoChanged(&TypedEventHandler::new(|_,_| {request_refresh(); Ok(())})),
        _ => s.TimelinePropertiesChanged(&TypedEventHandler::new(|_,_| {request_refresh(); Ok(())})),
    },|i,t|remove_token(s,i,t))?;
    *w=Some((s.clone(),tokens));
    Ok(())
}

fn read(s: &GlobalSystemMediaTransportControlsSession) -> Result<Now> {
    let props = s.TryGetMediaPropertiesAsync()?.get()?;
    let info = s.GetPlaybackInfo()?;
    let controls = info.Controls()?;
    let title = props.Title()?.to_string();
    let artist = props.Artist()?.to_string();
    let app = s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default();
    let playing = info.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing;
    let (position, length) = timeline(s, playing).unwrap_or((0.0, 0.0));
    // The art. Apps often change the song's name first and its cover a moment later, so for a
    // few seconds after a song starts it's read again each look; then it's kept.
    let song = format!("{app}|{title}|{artist}");
    let cached = ART.lock().ok().and_then(|a| a.as_ref().filter(|(k, _, _)| *k == song).map(|(_, art, seen)| (art.clone(), *seen)));
    let settled = cached.as_ref().is_some_and(|(_, seen)| seen.elapsed().as_secs() >= 6);
    let art = if settled {
        cached.map(|(art, _)| art)
    } else {
        let seen = cached.as_ref().map_or_else(std::time::Instant::now, |(_, seen)| *seen);
        match props.Thumbnail().ok().and_then(|t| decode(&t).ok()) {
            Some(px) => {
                // The same picture as before: keep it (nothing to draw again).
                let art = match cached {
                    Some((old, _)) if *old == px => old,
                    _ => Arc::new(px),
                };
                if let Ok(mut a) = ART.lock() {
                    *a = Some((song.clone(), art.clone(), seen));
                }
                Some(art)
            }
            None => cached.map(|(art, _)| art),
        }
    };
    Ok(Now {
        source: 0,
        sources: 1,
        session: Some(s.clone()),
        title,
        artist,
        app_icon: app_icon(&app),
        app,
        playing,
        can_prev: controls.IsPreviousEnabled().unwrap_or(false),
        can_next: controls.IsNextEnabled().unwrap_or(false),
        can_seek: controls.IsPlaybackPositionEnabled().unwrap_or(false),
        can_toggle: controls.IsPlayPauseToggleEnabled().unwrap_or(false) || controls.IsPlayEnabled().unwrap_or(false) || controls.IsPauseEnabled().unwrap_or(false),
        art,
        position,
        length,
        at: Some(std::time::Instant::now()),
    })
}

/// Where the song is now and how long it is, in seconds. Apps say where it was when they last
/// said so: if it's playing, it has moved on since.
fn timeline(s: &GlobalSystemMediaTransportControlsSession, playing: bool) -> Result<(f64, f64)> {
    let t = s.GetTimelineProperties()?;
    let secs = |d: i64| d as f64 / 10_000_000.0;
    let start = secs(t.StartTime()?.Duration);
    let length = secs(t.EndTime()?.Duration) - start;
    if length < 1.0 {
        return Ok((0.0, 0.0));
    }
    let mut pos = secs(t.Position()?.Duration) - start;
    let said = t.LastUpdatedTime()?.UniversalTime;
    if playing && said > 0 {
        let now = unsafe { windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime() };
        let now = ((now.dwHighDateTime as i64) << 32) | now.dwLowDateTime as i64;
        let since = secs(now - said);
        if (0.0..length).contains(&since) {
            pos += since;
        }
    }
    Ok((pos.clamp(0.0, length), length))
}

/// The album art as small BGRA pixels (at most 160 px a side; it's drawn small).
pub fn decode(thumb: &windows::Storage::Streams::IRandomAccessStreamReference) -> Result<(Vec<u8>, u32, u32)> {
    let stream: IRandomAccessStream = thumb.OpenReadAsync()?.get()?.cast()?;
    let decoder = BitmapDecoder::CreateAsync(&stream)?.get()?;
    let (w, h) = (decoder.PixelWidth()?, decoder.PixelHeight()?);
    if w == 0 || h == 0 {
        return Err(Error::from(E_FAIL));
    }
    let k = (160.0 / w.max(h) as f32).min(1.0);
    let (tw, th) = (((w as f32 * k).round() as u32).max(1), ((h as f32 * k).round() as u32).max(1));
    let transform = BitmapTransform::new()?;
    transform.SetScaledWidth(tw)?;
    transform.SetScaledHeight(th)?;
    transform.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
    let data = decoder
        .GetPixelDataTransformedAsync(BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied, &transform, ExifOrientationMode::RespectExifOrientation, ColorManagementMode::DoNotColorManage)?
        .get()?;
    let px = data.DetachPixelData()?.to_vec();
    if px.len() < (tw * th * 4) as usize {
        return Err(Error::from(E_FAIL));
    }
    Ok((px, tw, th))
}

#[derive(Clone, Copy)]
pub enum Button {
    Previous,
    PlayPause,
    Next,
}

/// Presses one of the playing app's buttons (off the dock's thread: it waits for the app).
pub fn press(now: &Now, b: Button) {
    let Some(s) = now.session.clone() else { return };
    std::thread::spawn(move || {
        let _ = match b {
            Button::Previous => s.TrySkipPreviousAsync().and_then(|a| a.get()),
            Button::PlayPause => s.TryTogglePlayPauseAsync().and_then(|a| a.get()),
            Button::Next => s.TrySkipNextAsync().and_then(|a| a.get()),
        };
    });
}

/// Jumps the playing song to `seconds` in (off the dock's thread: it waits for the app).
pub fn seek(now: &Now) {
    let Some(s) = now.session.clone() else { return };
    let seconds = now.position;
    std::thread::spawn(move || {
        // The app counts from where its timeline starts, in 100 ns steps.
        let start = s.GetTimelineProperties().and_then(|t| t.StartTime()).map(|t| t.Duration).unwrap_or(0);
        let _ = s.TryChangePlaybackPositionAsync(start + (seconds * 10_000_000.0) as i64).and_then(|a| a.get());
        // Read where the song really is, so the bar goes back if the app didn't move it.
        for wait in [500, 1500] {
            std::thread::sleep(std::time::Duration::from_millis(wait));
            request_refresh();
        }
    });
}

/// Brings the playing app to the front (or, a Store app with no window open, opens it).
pub fn open_player(now: &Now) {
    if now.app.is_empty() || crate::apps::focus_app(&now.app) {
        return;
    }
    if now.app.to_ascii_lowercase().ends_with(".exe") {
        if let Some(path) = process_path(&now.app) {
            let mut pt=POINT::default();
            unsafe { let _=windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut pt); }
            if crate::tray::open_from_tray(&path,pt) { return; }
            if crate::apps::requires_tray_activation(&path) || !crate::apps::show_hidden(&path) {
                crate::apps::launch(&path,"");
            }
        }
    } else {
        crate::apps::launch(&format!("shell:AppsFolder\\{}", now.app), "");
    }
}

/// Where a playing app's logo comes from.
#[derive(Debug, PartialEq)]
enum IconSource {
    /// A program: the logo of the running program by this name.
    Process(String),
    /// A Store app (or another registered app ID): its entry in the shell's app list.
    Shell(String),
    None,
}

fn icon_source(app: &str) -> IconSource {
    let app = app.trim();
    if app.is_empty() {
        IconSource::None
    } else if app.to_ascii_lowercase().ends_with(".exe") {
        IconSource::Process(app.to_string())
    } else {
        IconSource::Shell(format!("shell:AppsFolder\\{app}"))
    }
}

/// The full path of a running program, found by its file name.
fn process_path(exe: &str) -> Option<String> {
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW};
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut e = PROCESSENTRY32W { dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = None;
        if Process32FirstW(snap, &mut e).is_ok() {
            loop {
                let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(0);
                if String::from_utf16_lossy(&e.szExeFile[..n]).eq_ignore_ascii_case(exe) {
                    if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, e.th32ProcessID) {
                        let mut buf = [0u16; 1024];
                        let mut len = buf.len() as u32;
                        if QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok() {
                            found = Some(String::from_utf16_lossy(&buf[..len as usize]));
                        }
                        let _ = CloseHandle(h);
                    }
                    if found.is_some() {
                        break;
                    }
                }
                if Process32NextW(snap, &mut e).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
        found
    }
}

/// The playing app's logo (kept per app: looking it up is slow).
fn app_icon(app: &str) -> Option<Art> {
    static CACHE: Mutex<Vec<(String, Option<Art>)>> = Mutex::new(Vec::new());
    if let Some(hit) = CACHE.lock().ok().and_then(|c| c.iter().find(|(a, _)| a == app).map(|(_, i)| i.clone())) {
        return hit;
    }
    let path = match icon_source(app) {
        IconSource::Process(exe) => process_path(&exe),
        IconSource::Shell(p) => Some(p),
        IconSource::None => None,
    };
    let icon = path.and_then(|p| crate::apps::load_icon(&p, 64)).map(Arc::new);
    if let Ok(mut c) = CACHE.lock() {
        if c.len() > 16 {
            c.clear();
        }
        c.push((app.to_string(), icon.clone()));
    }
    icon
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_source_by_app_kind() {
        assert_eq!(icon_source("Spotify.exe"), IconSource::Process("Spotify.exe".into()));
        assert_eq!(icon_source("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"), IconSource::Shell("shell:AppsFolder\\SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify".into()));
        assert_eq!(icon_source(""), IconSource::None);
    }
}

#[test]
fn selected_player_survives_system_focus_changes_and_wraps() {
    assert_eq!(choose_source(3,Some(1),0,0),1);
    assert_eq!(choose_source(3,None,2,1),0);
    assert_eq!(choose_source(3,Some(0),2,-1),2);
}


#[test]
#[ignore="Reads live media metadata without sending playback commands"]
fn live_media_choices(){
    let manager=GlobalSystemMediaTransportControlsSessionManager::RequestAsync().unwrap().get().unwrap();
    let sessions=manager.GetSessions().unwrap();
    println!("{} sessions",sessions.Size().unwrap());
    for session in sessions{
        let source=read(&session).unwrap();
        if source.app.ends_with(".exe") {assert!(process_path(&source.app).is_some());}
        assert!(source.session.is_some());
    }
}
