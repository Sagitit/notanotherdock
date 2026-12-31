//! A frame clock in step with the display: while it runs, a window gets a message once per
//! frame Windows composes (240 times a second on a 240 Hz screen), instead of a timer's ~64.
//! Animations driven by it move as smoothly as the screen allows.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::System::{DispatcherQueue, DispatcherQueueHandler, DispatcherQueuePriority};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

#[derive(Default)]
pub struct FrameClock {
    state: Arc<Mutex<FrameState>>,
}

#[derive(Default, PartialEq, Eq)]
enum Worker {
    #[default]
    Stopped,
    Running,
    Waiting,
}

#[derive(Default)]
enum Pending {
    #[default]
    Ready,
    Posted { since: Instant, missed: bool },
    Drawing { since: Instant, missed: bool },
}

#[derive(Default)]
struct FrameState {
    worker: Worker,
    generation: usize,
    frame: usize,
    pending: Pending,
    timed: Timed,
}

/// Temporary: how evenly a movement ran, written to the log when it ends.
#[derive(Default)]
struct Timed {
    msg: u32,
    began: Option<Instant>,
    last: Option<Instant>,
    frames: u32,
    longest: f32,
    late: u32,
    waited: u64,
    worked: f32,
}

/// Temporary: how long drawing waited for the graphics card so far (microseconds).
pub static WAITED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

impl Timed {
    fn frame(&mut self, now: Instant) {
        if self.began.is_none() {
            (self.began, self.waited) = (Some(now), WAITED.load(Ordering::Relaxed));
        }
        if let Some(last) = self.last {
            let gap = (now - last).as_secs_f32() * 1000.0;
            self.longest = self.longest.max(gap);
            self.late += u32::from(gap > 9.0);
        }
        self.last = Some(now);
        self.frames += 1;
    }

    fn end(&mut self) {
        let t = std::mem::take(self);
        self.msg = t.msg;
        let (Some(began), Some(last)) = (t.began, t.last) else { return };
        let ms = (last - began).as_secs_f32() * 1000.0;
        if t.frames > 8 {
            let waited = (WAITED.load(Ordering::Relaxed) - t.waited) as f32 / 1000.0;
            crate::health::log(&format!("TIMED message {:#x}: {} pictures in {ms:.0} ms ({:.0} a second), longest gap {:.1} ms, {} over 9 ms, handler {:.0} ms, waiting to draw {waited:.0} ms", t.msg, t.frames, (t.frames - 1) as f32 * 1000.0 / ms.max(1.0), t.longest, t.late, t.worked));
        }
    }
}

impl FrameState {
    fn start(&mut self, generation: usize) -> bool {
        if self.worker == Worker::Running {
            return false;
        }
        self.worker = Worker::Running;
        self.generation = generation;
        self.pending = Pending::Ready;
        true
    }

    fn stop(&mut self) {
        self.worker = Worker::Stopped;
        self.pending = Pending::Ready;
        self.timed.end();
    }

    // True spends this beat on one post. Missed beats never pile up.
    fn beat(&mut self, now: Instant) -> bool {
        let limit = Duration::from_secs(1);
        match &mut self.pending {
            Pending::Ready => {}
            Pending::Posted { since, missed } => {
                *missed = true;
                if now.duration_since(*since) >= limit {
                    self.worker = Worker::Waiting;
                }
                return false;
            }
            Pending::Drawing { since, missed } => {
                if now.duration_since(*since) < limit {
                    *missed = true;
                    return false;
                }
                // The dispatcher lost our answer. A late one can't release the next frame.
            }
        }
        self.frame = self.frame.wrapping_add(1);
        self.pending = Pending::Posted { since: now, missed: false };
        true
    }

    fn arrived(&mut self, generation: usize, now: Instant) -> Option<(usize, bool)> {
        if generation != self.generation || self.worker == Worker::Stopped {
            return None;
        }
        let Pending::Posted { missed, .. } = self.pending else { return None };
        let resume = self.worker == Worker::Waiting;
        self.worker = Worker::Running;
        self.pending = Pending::Drawing { since: now, missed };
        self.timed.frame(now);
        Some((self.frame, resume))
    }

    fn release(&mut self, generation: usize, frame: usize, answered: bool, now: Instant) -> bool {
        if generation != self.generation || frame != self.frame {
            return false;
        }
        let Pending::Drawing { missed, since } = self.pending else { return false };
        self.timed.worked += now.duration_since(since).as_secs_f32() * 1000.0;
        self.pending = Pending::Ready;
        answered && missed && self.beat(now)
    }
}

fn post(state: &mut FrameState, h: isize, msg: u32) {
    if unsafe { PostMessageW(HWND(h as *mut _), msg, WPARAM(state.generation), LPARAM(0)) }.is_err() {
        state.stop();
    }
}

impl FrameClock {
    pub fn new() -> FrameClock {
        FrameClock::default()
    }

    /// Starts posting `msg` to `hwnd` each frame (does nothing if already running).
    pub fn start(&self, hwnd: HWND, msg: u32) {
        // A replacement clock can inherit the same window and message.
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        let generation = NEXT.fetch_add(1, Ordering::Relaxed);
        self.state.lock().unwrap().timed.msg = msg;
        if self.state.lock().unwrap().start(generation) {
            self.run(hwnd, msg, generation);
        }
    }

    fn run(&self, hwnd: HWND, msg: u32, generation: usize) {
        let shared = self.state.clone();
        let h = hwnd.0 as isize;
        std::thread::spawn(move || loop {
            // Windows may return at once when nothing changes. Never spin.
            let t = Instant::now();
            if unsafe { DwmFlush() }.is_err() || t.elapsed() < Duration::from_millis(2) {
                std::thread::sleep(Duration::from_millis(4));
            }
            let mut state = shared.lock().unwrap();
            if state.worker != Worker::Running || state.generation != generation {
                break;
            }
            if state.beat(Instant::now()) {
                post(&mut state, h, msg);
            }
            if state.worker != Worker::Running {
                break;
            }
        });
    }

    pub fn stop(&self) {
        self.state.lock().unwrap().stop();
    }

    /// Acknowledges a frame for the current run, returning false for stale messages.
    pub fn arrived(&self, hwnd: HWND, msg: u32, generation: usize) -> bool {
        let arrival = self.state.lock().unwrap().arrived(generation, Instant::now());
        let Some((frame, resume)) = arrival else { return false };
        if resume {
            self.run(hwnd, msg, generation);
        }
        // The caller hasn't drawn yet. Give Composition a turn when this handler
        // returns, even when another beat comes while the caller draws.
        let queued = DispatcherQueue::GetForCurrentThread().and_then(|queue| {
            let shared = Arc::downgrade(&self.state);
            let h = hwnd.0 as isize;
            queue.TryEnqueueWithPriority(DispatcherQueuePriority::Low, &DispatcherQueueHandler::new(move || {
                if let Some(shared) = shared.upgrade() {
                    let mut state = shared.lock().unwrap();
                    if state.release(generation, frame, true, Instant::now()) {
                        post(&mut state, h, msg);
                    }
                }
                Ok(())
            }))
        });
        if !matches!(queued, Ok(true)) {
            // No queue, or shutting down: let the next beat through as before.
            self.state.lock().unwrap().release(generation, frame, false, Instant::now());
        }
        true
    }
}

impl Drop for FrameClock {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drawing(now: Instant) -> FrameState {
        let mut s = FrameState::default();
        assert!(s.start(1));
        assert!(s.beat(now));
        assert_eq!(s.arrived(1, now), Some((1, false)));
        s
    }

    #[test]
    fn fast_frames_use_every_beat() {
        let t = Instant::now();
        let mut s = drawing(t);
        for i in 1..=240 {
            let now = t + Duration::from_millis(i * 4);
            assert!(!s.release(1, i as usize, true, now));
            assert!(s.beat(now));
            assert!(s.arrived(1, now).is_some());
        }
    }

    #[test]
    fn slow_frames_spend_only_one_missed_beat() {
        let t = Instant::now();
        let mut s = drawing(t);
        for _ in 0..5 {
            assert!(!s.beat(t));
        }
        assert!(s.release(1, 1, true, t));
        assert!(!s.release(1, 1, true, t));
        assert!(!s.beat(t)); // This beat came before dispatch.
        assert_eq!(s.arrived(1, t), Some((2, false)));
        assert!(s.release(1, 2, true, t));
    }

    #[test]
    fn failed_request_allows_the_next_beat() {
        let t = Instant::now();
        let mut s = drawing(t);
        assert!(!s.release(1, 1, false, t));
        assert!(s.beat(t));
    }

    #[test]
    fn stop_and_restart_ignore_old_answers_and_messages() {
        let t = Instant::now();
        let mut s = drawing(t);
        assert!(!s.start(2));
        s.stop();
        assert!(!s.release(1, 1, true, t));
        assert!(s.start(2));
        assert!(s.beat(t));
        assert_eq!(s.arrived(1, t), None);
        assert_eq!(s.arrived(2, t), Some((2, false)));
        assert!(!s.beat(t));
        assert!(!s.release(1, 1, true, t));
        assert!(s.release(2, 2, true, t));
    }

    #[test]
    fn lost_answer_recovers_without_releasing_a_later_frame() {
        let t = Instant::now();
        let mut s = drawing(t);
        assert!(!s.beat(t + Duration::from_millis(999)));
        let later = t + Duration::from_secs(1);
        assert!(s.beat(later));
        assert_eq!(s.arrived(1, later), Some((2, false)));
        assert!(!s.beat(later));
        assert!(!s.release(1, 1, true, later));
        assert!(s.release(1, 2, true, later));
    }

    #[test]
    fn delayed_message_resumes_without_a_duplicate() {
        let t = Instant::now();
        let mut s = drawing(t);
        assert!(!s.release(1, 1, true, t));
        assert!(s.beat(t));
        let later = t + Duration::from_secs(1);
        assert!(!s.beat(later));
        assert_eq!(s.arrived(1, later), Some((2, true)));
        assert_eq!(s.arrived(1, later), None);
        assert!(s.release(1, 2, true, later));
    }
}
