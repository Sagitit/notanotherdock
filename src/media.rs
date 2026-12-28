//! What's playing: the song, the artist, the album art and whether it's playing, from whichever
//! app Windows says is playing (Spotify, a browser, Apple Music, VLC…), and its play/pause,
//! next and previous buttons. The same source as Windows' own media controls.
//!
//! Nothing is asked over and over: Windows tells us when the playing app, the song or play/pause
//! changes (on threads of its own), the new state is kept here, and the dock is told to show it.
//!
//! Play/pause and the song's position are read only inside those notices (see `Heard`): read at
//! any other moment, Windows can be replacing them, and that crashed the dock.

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
    /// Where the app's own count starts (100 ns steps): `position` is counted from there.
    pub(crate) origin: i64,
    /// What the app last said, and that it's still about the song before (see `Timeline::left_over`).
    timeline: Option<Timeline>,
    left_over: bool,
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

    /// Fills in what the app doesn't say, or says wrong, from what showed before (`old`).
    fn follow(&mut self, old: &Now, now: i64) {
        let same = self.app == old.app && self.title == old.title && self.artist == old.artist;
        self.left_over = self.app == old.app && self.timeline.zip(old.timeline).is_some_and(|(new, before)| {
            new.left_over(&before, now, old.playing) || same && new == before
        }) && (!same || old.left_over);
        // Some apps (Zen, Firefox) go back to saying a song is 0 s long, e.g. after pause and
        // play: keep what they said before for the same song, moved on to where it is now.
        if same && (self.length < 1.0 || self.left_over) {
            if let Some((at, _)) = old.progress() {
                self.length = old.length;
                self.position = at as f64 * old.length;
                self.at = Some(std::time::Instant::now());
            }
        } else if self.left_over {
            // The next song has only just started. How long it is, the app will say in a moment
            // (BitChord sometimes never does: then the last one's length has to do).
            self.position = 0.0;
        }
        // Dragging the bar would jump to a point worked out from the other song's length.
        self.can_seek &= !self.left_over;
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

/// What a player last said about play/pause and its position.
///
/// `GetPlaybackInfo` and `GetTimelineProperties` hand out an object Windows keeps, and Windows
/// swaps it for a new one without a lock. Asking from another thread at that moment frees it
/// twice (heap corruption, 0xc0000374). The thread that swaps it also calls our handlers, so
/// they read it there and leave the values here for everyone else.
#[derive(Default)]
struct Heard {
    playback: Option<Playback>,
    timeline: Option<Timeline>,
}

#[derive(Clone, Copy)]
struct Playback {
    playing: bool,
    can_prev: bool,
    can_next: bool,
    can_seek: bool,
    can_toggle: bool,
}

/// In 100 ns steps, as the app gave them; `said` is when it did.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Timeline {
    start: i64,
    end: i64,
    position: i64,
    said: i64,
}

/// A player being listened to.
struct Watch {
    session: Session,
    tokens: [EventRegistrationToken; 3],
    heard: Arc<Mutex<Heard>>,
    /// It's the one on the dock (or one kept off it as a mere sound): its song and position matter, not only whether it plays.
    shown: Arc<AtomicBool>,
}

impl Watch {
    fn playback(&self) -> Option<Playback> {
        self.heard.lock().ok()?.playback
    }
    fn timeline(&self) -> Option<Timeline> {
        self.heard.lock().ok()?.timeline
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        for (i, t) in self.tokens.into_iter().enumerate() {
            remove_token(&self.session, i, t);
        }
    }
}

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
    let mut watched=Vec::new();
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

fn look(manager: &Manager, watched: &mut Vec<Watch>) -> bool {
    let system = manager.GetCurrentSession().ok();
    let mut sessions: Vec<_> = manager.GetSessions().ok().map(|v|v.into_iter().collect()).unwrap_or_default();
    // Windows' "current" player is an object of its own, also when it's one of the listed ones.
    let subscribed = watch(watched, sessions.iter().chain(system.as_ref().filter(|_| sessions.is_empty())));
    // Not music or a video, e.g. an app's voice sample: not on the dock, but listened to, since
    // what the app plays next can be a real one.
    let sounds: Vec<_> = watched.iter().filter(|w| only_a_sound(w)).map(|w| w.session.clone()).collect();
    sessions.retain(|s| !sounds.contains(s));
    let system = system.filter(|s| !sounds.contains(s) && !(sessions.is_empty() && !sounds.is_empty()));
    let playing = |s:&Session| watched.iter().find(|w|w.session==*s).and_then(Watch::playback).is_some_and(|p|p.playing);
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
    for w in watched.iter() {
        w.shown.store(session.as_ref() == Some(&w.session) || sounds.contains(&w.session), Ordering::Release);
    }
    // A player can briefly withhold metadata while toggling playback.
    // Keep its existing tile until the next event for this same session.
    let now = session.and_then(|s| {
        let fresh = watched.iter().find(|w| w.session == s).and_then(|w| read(w).ok()).filter(|n| !n.title.trim().is_empty());
        fresh.or_else(|| current().filter(|n| n.session.as_ref() == Some(&s)))
    }).map(|mut n| {
        n.source=source; n.sources=sessions.len().max(1); n
    });
    let mut now = now;
    if let Ok(mut n) = NOW.lock() {
        if let (Some(new), Some(old)) = (now.as_mut(), n.as_ref()) {
            new.follow(old, system_time());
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

/// Listens to these players and stops listening to the others. False if one couldn't be.
fn watch<'a>(watched: &mut Vec<Watch>, sessions: impl Iterator<Item = &'a Session>) -> bool {
    let sessions: Vec<_> = sessions.collect();
    watched.retain(|w| sessions.contains(&&w.session));
    let mut all = true;
    for s in sessions {
        if !watched.iter().any(|w| w.session == *s) {
            match listen(s) {
                Ok(w) => watched.push(w),
                Err(_) => all = false,
            }
        }
    }
    all
}

fn listen(s: &Session) -> Result<Watch> {
    let heard = Arc::new(Mutex::new(Heard::default()));
    let shown = Arc::new(AtomicBool::new(false));
    let tokens = subscribe(|i| {
        let (heard, shown) = (heard.clone(), shown.clone());
        match i {
            0 => s.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                if shown.load(Ordering::Acquire) { request_refresh(); }
                Ok(())
            })),
            1 => s.PlaybackInfoChanged(&TypedEventHandler::new(move |s: &Option<Session>, _| {
                if let Some(p) = s.as_ref().and_then(|s| playback(s).ok()) {
                    if let Ok(mut h) = heard.lock() { h.playback = Some(p); }
                }
                request_refresh();
                Ok(())
            })),
            _ => s.TimelinePropertiesChanged(&TypedEventHandler::new(move |s: &Option<Session>, _| {
                if let Some(t) = s.as_ref().and_then(|s| timeline(s).ok()) {
                    if let Ok(mut h) = heard.lock() { h.timeline = Some(t); }
                }
                if shown.load(Ordering::Acquire) { request_refresh(); }
                Ok(())
            })),
        }
    }, |i, t| remove_token(s, i, t))?;
    // A paused player may say nothing for hours, so what it said before now is asked for here,
    // once per player. What a notice brought meanwhile is newer and stays.
    let (p, t) = (playback(s).ok(), timeline(s).ok());
    if let Ok(mut h) = heard.lock() {
        h.playback = h.playback.or(p);
        h.timeline = h.timeline.or(t);
    }
    Ok(Watch { session: s.clone(), tokens, heard, shown })
}

/// Only for `listen` and its handlers (see `Heard`).
fn playback(s: &Session) -> Result<Playback> {
    let info = s.GetPlaybackInfo()?;
    let c = info.Controls()?;
    Ok(Playback {
        playing: info.PlaybackStatus()? == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing,
        can_prev: c.IsPreviousEnabled().unwrap_or(false),
        can_next: c.IsNextEnabled().unwrap_or(false),
        can_seek: c.IsPlaybackPositionEnabled().unwrap_or(false),
        can_toggle: c.IsPlayPauseToggleEnabled().unwrap_or(false) || c.IsPlayEnabled().unwrap_or(false) || c.IsPauseEnabled().unwrap_or(false),
    })
}

/// Only for `listen` and its handlers (see `Heard`).
fn timeline(s: &Session) -> Result<Timeline> {
    let t = s.GetTimelineProperties()?;
    Ok(Timeline {
        start: t.StartTime()?.Duration,
        end: t.EndTime()?.Duration,
        position: t.Position()?.Duration,
        said: t.LastUpdatedTime()?.UniversalTime,
    })
}

/// Apps that make any sound can appear as a player, and say it's music. A short one from a
/// player with no next or previous, artist or picture is a voice sample or an alert.
fn only_a_sound(w: &Watch) -> bool {
    let (Some(p), Some(t)) = (w.playback(), w.timeline()) else { return false };
    if !could_be_a_sound(&p, &t) { return false }
    let Ok(props) = w.session.TryGetMediaPropertiesAsync().and_then(|a| a.get()) else { return false };
    let video = props.PlaybackType().and_then(|t| t.Value()).is_ok_and(|t| t == windows::Media::MediaPlaybackType::Video);
    !video && props.Artist().is_ok_and(|a| a.to_string().trim().is_empty()) && props.Thumbnail().is_err()
}

/// What is known without asking the player. No length yet, or a live stream: not a sound.
fn could_be_a_sound(p: &Playback, t: &Timeline) -> bool {
    const SHORT: i64 = 60 * 10_000_000;
    !p.can_prev && !p.can_next && (1..SHORT).contains(&(t.end - t.start))
}

#[test]
fn a_voice_sample_is_not_music_but_a_song_or_a_film_is() {
    let player = |skips: bool| Playback { playing: true, can_prev: skips, can_next: skips, can_seek: true, can_toggle: true };
    let long = |tenths: i64| Timeline { start: 0, end: tenths * 1_000_000, position: 0, said: 0 };
    for sample in [56, 86, 98, 92] { assert!(could_be_a_sound(&player(false), &long(sample))); }
    assert!(!could_be_a_sound(&player(true), &long(2479)), "a song");
    assert!(!could_be_a_sound(&player(true), &long(300)), "a short song in a list");
    assert!(!could_be_a_sound(&player(false), &long(54_000)), "a film");
    assert!(!could_be_a_sound(&player(false), &long(0)), "a live stream");
}

fn read(w: &Watch) -> Result<Now> {
    let s = &w.session;
    let props = s.TryGetMediaPropertiesAsync()?.get()?;
    let info = w.playback().ok_or_else(|| Error::from(E_FAIL))?;
    let title = props.Title()?.to_string();
    let artist = props.Artist()?.to_string();
    let app = s.SourceAppUserModelId().map(|h| h.to_string()).unwrap_or_default();
    let said = w.timeline();
    let (position, length) = said.map_or((0.0, 0.0), |t| t.at(system_time(), info.playing));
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
        playing: info.playing,
        can_prev: info.can_prev,
        can_next: info.can_next,
        can_seek: info.can_seek,
        can_toggle: info.can_toggle,
        art,
        position,
        length,
        at: Some(std::time::Instant::now()),
        origin: said.map_or(0, |t| t.start),
        timeline: said,
        left_over: false,
    })
}

fn system_time() -> i64 {
    let now = unsafe { windows::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime() };
    ((now.dwHighDateTime as i64) << 32) | now.dwLowDateTime as i64
}

impl Timeline {
    /// After a song that ended by itself, an app can go on giving that song's length and end, for
    /// a moment or for all of the next one. `before` is what it said last. Only near the end
    /// (songs can overlap by some seconds): in a long mix the title changes and this stays right.
    fn left_over(&self, before: &Timeline, now: i64, playing: bool) -> bool {
        const OVERLAP: f64 = 15.0;
        let (pos, length) = self.at(now, playing);
        length >= 1.0 && (self.start, self.end) == (before.start, before.end) && pos + OVERLAP >= length
    }

    /// Where the song is at `now` and how long it is, in seconds. Apps say where it was when
    /// they last said so: if it's playing, it has moved on since.
    fn at(&self, now: i64, playing: bool) -> (f64, f64) {
        let secs = |d: i64| d as f64 / 10_000_000.0;
        let length = secs(self.end) - secs(self.start);
        if length < 1.0 {
            return (0.0, 0.0);
        }
        let mut pos = secs(self.position) - secs(self.start);
        if playing && self.said > 0 {
            let since = secs(now - self.said);
            if (0.0..length).contains(&since) {
                pos += since;
            }
        }
        (pos.clamp(0.0, length), length)
    }
}

#[test]
fn the_end_of_the_last_song_is_not_where_the_next_one_is() {
    const S: i64 = 10_000_000;
    let song = |title: &str, end: i64, position: i64, said: i64, now: i64| {
        let t = Timeline { start: 0, end: end * S, position: position * S, said: said * S };
        let (position, length) = t.at(now * S, true);
        Now { app: "player".into(), title: title.into(), playing: true, can_seek: true, length, position,
            at: Some(std::time::Instant::now()), timeline: Some(t), ..Default::default() }
    };
    let after = |mut new: Now, old: &Now, now: i64| { new.follow(old, now * S); new };
    // As BitChord does: the next song starts 4 s early, with nothing new said about where it is.
    let first = song("one", 260, 215, 1000, 1041);
    let mut next = after(song("two", 260, 215, 1000, 1041), &first, 1041);
    assert!(next.left_over && !next.can_seek && next.position == 0.0);
    // Much later, still the same: it carries on from where it was.
    next.position = 60.0;
    let again = after(song("two", 260, 215, 1000, 1101), &next, 1101);
    assert!(again.left_over && (again.position - 60.0).abs() < 1.0);
    // After a pause it says the last song's very end: not believed either.
    let paused = after(song("two", 260, 260, 1110, 1110), &again, 1110);
    assert!(paused.left_over && (paused.position - 60.0).abs() < 1.0);
    // It says where the song really is, and that's what counts, to its end.
    let right = after(song("two", 326, 61, 1111, 1111), &paused, 1111);
    assert!(!right.left_over && right.can_seek && right.position == 61.0 && right.length == 326.0);
    let end = after(song("two", 326, 61, 1111, 1370), &right, 1370);
    assert!(!end.left_over && end.position == 320.0);
    // Skipped to the next, and a mix whose title changes half-way: as the app says.
    let skipped = after(song("three", 326, 0, 1371, 1371), &end, 1371);
    assert!(!skipped.left_over && skipped.position == 0.0);
    let mix = after(song("four", 326, 0, 1371, 1471), &skipped, 1471);
    assert!(!mix.left_over && mix.position == 100.0);
}

#[test]
fn a_song_moves_on_from_where_its_app_last_said_it_was() {
    const S: i64 = 10_000_000;
    let t = Timeline { start: 5 * S, end: 205 * S, position: 15 * S, said: 1000 * S };
    assert_eq!(t.at(1030 * S, true), (40.0, 200.0));
    assert_eq!(t.at(1030 * S, false), (10.0, 200.0));
    // Said longer ago than the song lasts, or never: where it was then.
    assert_eq!(t.at(1300 * S, true), (10.0, 200.0));
    assert_eq!(Timeline { said: 0, ..t }.at(1030 * S, true), (10.0, 200.0));
    // No length: the app doesn't say.
    assert_eq!(Timeline { end: 5 * S, ..t }.at(1030 * S, true), (0.0, 0.0));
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

/// The point `now` asks for, as the app counts it. `now` can be a while old (its bar was being
/// dragged), so what `latest` says about where the same player starts goes first.
fn seek_target(now: &Now, latest: Option<Now>) -> i64 {
    let origin = latest.filter(|l| l.session == now.session).map_or(now.origin, |l| l.origin);
    origin + (now.position * 10_000_000.0) as i64
}

#[test]
fn a_jump_is_counted_from_where_the_player_starts_now() {
    let dragged = Now { position: 1.5, origin: 50_000_000, ..Default::default() };
    assert_eq!(seek_target(&dragged, None), 65_000_000);
    assert_eq!(seek_target(&dragged, Some(Now { origin: 90_000_000, ..Default::default() })), 105_000_000);
}

/// Jumps the playing song to `seconds` in (off the dock's thread: it waits for the app).
pub fn seek(now: &Now) {
    let Some(s) = now.session.clone() else { return };
    // The app counts from where its timeline starts, in 100 ns steps.
    let to = seek_target(now, current());
    std::thread::spawn(move || {
        let _ = s.TryChangePlaybackPositionAsync(to).and_then(|a| a.get());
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
    } else if crate::apps::app_exists(&now.app) {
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
        let source=read(&listen(&session).unwrap()).unwrap();
        if source.app.ends_with(".exe") {assert!(process_path(&source.app).is_some());}
        assert!(source.session.is_some());
    }
}

#[test]
#[ignore="Needs a player that keeps changing song, position and play/pause"]
fn live_player_is_followed(){
    start(HWND::default());
    let mut seen=Vec::new();
    for _ in 0..100 {
        std::thread::sleep(std::time::Duration::from_millis(200));
        if let Some(n)=current() {seen.push((n.title,n.playing,n.position as i64,n.length as i64,n.sources));}
    }
    seen.dedup();
    println!("{seen:?}");
    let kinds=|f:fn(&(String,bool,i64,i64,usize))->String| seen.iter().map(f).collect::<std::collections::HashSet<_>>().len();
    assert!(kinds(|n|n.0.clone())>1,"the song never changed");
    assert!(kinds(|n|n.1.to_string())==2,"play/pause never changed");
    assert!(kinds(|n|n.2.to_string())>5,"the position never moved");
    assert!(seen.iter().all(|n|n.3>0),"the length was missing");
}
