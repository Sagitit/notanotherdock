//! Shell work stays off the compositor thread. Each live source owns one
//! answer. Removing its last ticket discards any in-flight result.
use crate::apps::{self, IconPixels};
use std::{
    sync::{
        Arc, LazyLock, Mutex, Weak,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

#[derive(Default)]
pub struct Source {
    current: Mutex<(u64, Option<Arc<IconPixels>>)>,
}
pub type Ticket = Arc<Source>;

impl Source {
    pub fn read(&self) -> (u64, Option<Arc<IconPixels>>) {
        self.current
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

struct Job {
    path: String,
    running: bool,
    ticket: Weak<Source>,
    revision: Option<apps::IconStamp>,
    last: Option<Instant>,
}

impl Job {
    fn process(&mut self, fetch: impl FnOnce(&str, bool) -> Option<IconPixels>) -> bool {
        if self.ticket.strong_count() == 0 {
            return false;
        }
        let before = apps::icon_stamp(&self.path);
        if self.revision.as_ref() == Some(&before)
            && self.last.is_some_and(|deadline| Instant::now() < deadline)
        {
            return false;
        }
        let image = fetch(&self.path, self.running).filter(apps::visible_icon);
        if before != apps::icon_stamp(&self.path) {
            return false;
        }
        let Some(source) = self.ticket.upgrade() else {
            return false;
        };
        let seconds = if image.is_none() { 30 } else if self.path.starts_with(apps::APPS_FOLDER) { 300 } else { 1800 };
        self.last = Some(Instant::now() + Duration::from_secs(seconds));
        let unchanged = self.revision.as_ref() == Some(&before);
        self.revision = Some(before);
        let mut current = source.current.lock().unwrap_or_else(|e| e.into_inner());
        // A temporary shell failure shouldn't replace a working icon with a placeholder.
        if unchanged && image.is_none() && current.1.is_some() {
            return false;
        }
        if current.0 != 0 && current.1.as_deref() == image.as_ref() {
            return false;
        }
        static REV: AtomicU64 = AtomicU64::new(1);
        *current = (REV.fetch_add(1, Ordering::Relaxed), image.map(Arc::new));
        true
    }
}

fn extract(path: &str, running: bool) -> Option<IconPixels> {
    if let Some(state) = path.strip_prefix(crate::dock::BIN_ICON) {
        crate::filedrop::bin_icon(state == "full", 256)
    } else if running {
        apps::load_running_icon(path, 256)
    } else {
        apps::load_icon_now(path, 256)
    }
}

static WORKER: LazyLock<mpsc::SyncSender<Job>> = LazyLock::new(|| {
    let (tx, rx) = mpsc::sync_channel::<Job>(128);
    std::thread::spawn(move || {
        use windows::Win32::System::Com::*;
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let mut watched = Vec::<Job>::new();
        let mut next = Instant::now() + Duration::from_secs(5);
        loop {
            if Instant::now() >= next {
                watched.retain(|j| j.ticket.strong_count() > 0);
                let mut changed = false;
                for j in &mut watched {
                    changed |= j.process(extract);
                }
                if changed {
                    crate::refresh_soon();
                }
                next = Instant::now() + Duration::from_secs(5);
            }
            match rx.recv_timeout(next.saturating_duration_since(Instant::now())) {
                Ok(mut j) => {
                    if j.process(extract) {
                        crate::refresh_soon();
                    }
                    if j.ticket.strong_count() > 0 {
                        watched.push(j);
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => (),
                Err(_) => break,
            }
        }
    });
    tx
});

pub fn request(path: &str, running: bool) -> Option<Ticket> {
    // All docks use the same source pixels, then render at their own DPI.
    static SOURCES: LazyLock<Mutex<std::collections::HashMap<(String, bool), Weak<Source>>>> =
        LazyLock::new(|| Mutex::new(std::collections::HashMap::new()));
    let key = (path.to_owned(), running);
    let mut sources = SOURCES.lock().ok()?;
    if let Some(ticket) = sources.get(&key).and_then(Weak::upgrade) {
        return Some(ticket);
    }
    sources.retain(|_, source| source.strong_count() > 0);
    let ticket = Arc::new(Source::default());
    WORKER
        .try_send(Job {
            path: path.into(),
            running,
            ticket: Arc::downgrade(&ticket),
            revision: None,
            last: None,
        })
        .ok()?;
    sources.insert(key, Arc::downgrade(&ticket));
    Some(ticket)
}

#[test]
fn slow_provider_does_not_block_reads_or_publish_stale_art() {
    let path = std::env::temp_dir().join(format!("hd-art-{}.ico", std::process::id()));
    let ticket = Arc::new(Source::default());
    let mut j = Job {
        path: path.to_string_lossy().into_owned(),
        running: false,
        ticket: Arc::downgrade(&ticket),
        revision: None,
        last: None,
    };
    let (ready, waiting) = mpsc::channel();
    let (go, resume) = mpsc::channel();
    let handle = std::thread::spawn(move || {
        assert!(!j.process(|_, _| {
            ready.send(()).unwrap();
            resume.recv_timeout(Duration::from_secs(3)).unwrap();
            Some((vec![255; 4], 1, 1))
        }));
        j
    });
    waiting.recv_timeout(Duration::from_secs(3)).unwrap();
    assert_eq!(ticket.read().0, 0);
    drop(std::fs::File::create_new(&path).unwrap());
    go.send(()).unwrap();
    let mut j = handle.join().unwrap();
    assert!(j.process(|_, _| Some((vec![255; 4], 1, 1))));
    let v = ticket.read().0;
    assert!(!j.process(|_, _| panic!()));
    j.last = None;
    assert!(!j.process(|_, _| None));
    assert_eq!(ticket.read().0, v);
    assert!(ticket.read().1.is_some());
    std::fs::write(&path, "new").unwrap();
    assert!(j.process(|_, _| Some((vec![128; 4], 1, 1))));
    assert_ne!(v, ticket.read().0);
    std::fs::remove_file(path).unwrap();
    drop(ticket);
    assert!(!j.process(|_, _| panic!()));
}
