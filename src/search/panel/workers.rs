use super::*;

impl DockSearch {
    pub(super) fn start_workers(&mut self) {
        let (tx, rx) = mpsc::channel();
        self.catalog.rx = Some(rx);
        let cached = self.cfg.search.apps.then(providers::cached).flatten();
        self.catalog.loading = self.cfg.search.apps && cached.is_none();
        let refresh = self.cfg.search.apps && cached.as_ref().is_none_or(|(_, fresh)| !fresh);
        if let Some((apps, _)) = cached {
            self.catalog.items.extend(apps);
        }
        let h = self.hwnd.0 as isize;
        let notify = move || unsafe {
            let _ = PostMessageW(HWND(h as _), READY, WPARAM(0), LPARAM(0));
        };
        if self.cfg.search.app_icons {
            self.art.start(icon_size(self.s), refresh, tx.clone(), notify);
        }
        if refresh {
            let sender = tx.clone();
            std::thread::spawn(move || {
                providers::com(|| {
                    if sender.send(Update::Apps(providers::reload())).is_ok() {
                        notify()
                    }
                })
            });
        }
        self.catalog.start_files(&self.cfg.search, &mut self.sync, tx, notify);
    }
}

impl SearchArtwork {
    fn start(&mut self, size: i32, refresh: bool, replies: Sender<Update>, notify: impl Fn() + Send + 'static) {
        if self.px != size || refresh {
            self.icons.clear();
            self.px = size;
        }
        let (wake, requests) = mpsc::sync_channel(1);
        let latest = std::sync::Arc::new(std::sync::Mutex::new(Vec::<ArtworkJob>::new()));
        self.requests = Some(ArtworkRequests { wake, latest: latest.clone() });
        std::thread::spawn(move || {
            providers::com(|| {
                let mut failed = std::collections::HashMap::<String,std::time::Instant>::new();
                let take_latest = || {
                    let mut batch = latest.lock().unwrap();
                    let _ = requests.try_recv();
                    std::mem::take(&mut *batch)
                };
                let mut jobs = vec![];
                let mut retries = vec![];
                loop {
                    if jobs.is_empty() {
                        let next = if retries.is_empty() {
                            if requests.recv().is_err() { break; }
                            true
                        } else {
                            match requests.recv_timeout(std::time::Duration::from_millis(350)) {
                                Ok(()) => true,
                                Err(mpsc::RecvTimeoutError::Timeout) => false,
                                Err(_) => break,
                            }
                        };
                        if next {
                            retries.clear();
                            jobs = take_latest();
                        } else { jobs = std::mem::take(&mut retries); }
                    }
                    let Some((path,kind)) = jobs.pop() else { continue };
                    let retry = failed.get(&path).map(|time|time.elapsed());
                    if retry.is_some_and(|age|age.as_millis() < 300) {
                        retries.push((path,kind));
                    } else {
                        let pixels = crate::apps::search_icon(&path,kind,size).filter(crate::apps::visible_icon);
                        if pixels.is_none() {
                            failed.retain(|_,at| at.elapsed().as_secs() < 3);
                            if retry.is_none() { retries.push((path.clone(),kind)); }
                            else { crate::diagnostics::fault(crate::diagnostics::Fault::SearchIcon); }
                            failed.insert(path.clone(),std::time::Instant::now());
                        } else {
                            failed.remove(&path);
                            if replies.send(Update::Icon(path,pixels)).is_err() { break; }
                            notify();
                        }
                    }
                    match requests.try_recv() {
                        Ok(()) => {
                            retries.clear();
                            jobs = take_latest();
                        }
                        Err(mpsc::TryRecvError::Disconnected) => break,
                        Err(_) => {}
                    }
                }
            })
        });
    }
}

impl SearchCatalog {
    fn start_files(
        &mut self,
        options: &crate::config::SearchConfig,
        synced: &mut SyncedFiles,
        tx: Sender<Update>,
        notify: impl Fn() + Copy + Send + 'static,
    ) {
        let work = options.work;
        let excluded = crate::search::Exclusions::new(&options.excluded_folders);
        let extra = options.sync_folder.clone();
        let shared = std::sync::Arc::new(std::sync::OnceLock::<Vec<String>>::new());
        let limit = crate::search::SCROLLBACK as u32;
        let (names, contents) = (options.files, options.contents);
        synced.tx = None;
        synced.files.clear();
        synced.found = None;
        synced.partial = false;
        if work {
            let (sender, requests) = mpsc::channel::<String>();
            synced.tx = Some(sender);
            let results = tx.clone();
            let extra = extra.clone();
            let shared = shared.clone();
            let excluded = excluded.clone();
            std::thread::spawn(move || {
                let mut catalog = None;
                while let Ok(mut q) = requests.recv() {
                    for newer in requests.try_iter() { q = newer; }
                    if q.is_empty() { continue; }
                    let roots = shared.get_or_init(|| providers::sync_roots(&extra));
                    if catalog.is_none() {
                        catalog = providers::synced_names(roots, &excluded, || loop {
                            match requests.try_recv() {
                                Ok(newer) => q = newer,
                                Err(mpsc::TryRecvError::Empty) => return !q.is_empty(),
                                Err(mpsc::TryRecvError::Disconnected) => return false,
                            }
                        });
                    }
                    let Some((items,partial)) = catalog.as_ref() else { continue };
                    if q.is_empty() { continue; }
                    let terms = addons::work_terms(&q, true).unwrap_or(q.trim());
                    let matches = providers::name_matches(items, terms, limit as usize);
                    if results.send(Update::Synced(q, matches, !roots.is_empty(), *partial)).is_err() { break; }
                    notify();
                }
            });
        }
        if names || contents || work {
            let learn = options.file_learning;
            let frequent = if names && options.frequent { options.limit as usize } else { 0 };
            let (sender, requests) = mpsc::channel::<String>();
            self.tx = Some(sender);
            std::thread::spawn(move || {
                if learn {
                    let (history, paths) = learning::file_history(frequent, &excluded);
                    if !history.is_empty() {
                        if tx.send(Update::LearnedFiles(history, paths)).is_err() { return; }
                        notify();
                    }
                }
                providers::com(|| {
                    let mut waiting = None;
                    while let Some(mut q) = waiting.take().or_else(|| requests.recv().ok()) {
                        for newer in requests.try_iter() {
                            q = newer;
                        }
                        if q.is_empty() { continue; }
                        let (terms, roots) = if let Some(terms) = addons::work_terms(&q, work) {
                            (terms, Some(shared.get_or_init(|| providers::sync_roots(&extra)).as_slice()))
                        } else {
                            (q.as_str(), None)
                        };
                        let query = crate::search::index_query(terms, names || roots.is_some(), contents, limit, roots, &excluded);
                        let mut hits = query
                            .map_or(Some(vec![]), |sql| providers::files(&sql).inspect_err(|_| { crate::diagnostics::fault(crate::diagnostics::Fault::SearchIndex); }).ok());
                        if let Some(rows) = &mut hits { rows.retain(|row| !excluded.contains(&row.target)); }
                        // Nothing carries the name as typed: look wider and compare for typos.
                        let similar = hits.as_ref()
                            .filter(|rows| (names || roots.is_some()) && !providers::any_named(rows, terms))
                            .and_then(|_| crate::search::similar_query(terms, roots, &excluded));
                        if let Some(sql) = similar {
                            // Show what there is first. A newer query makes the wider look pointless.
                            if tx.send(Update::Files(q.clone(), hits.clone(), true)).is_err() { break; }
                            notify();
                            let mut current = || {
                                if let Some(newer) = requests.try_iter().last() { waiting = Some(newer); }
                                waiting.is_none()
                            };
                            if !current() { continue; }
                            let mut rows = providers::files_while(&sql, &mut current)
                                .inspect_err(|_| { crate::diagnostics::fault(crate::diagnostics::Fault::SearchIndex); })
                                .unwrap_or_default();
                            if !current() { continue; }
                            rows.retain(|row| !excluded.contains(&row.target));
                            let rows = providers::name_matches(&rows, terms, limit as usize);
                            if let Some(hits) = &mut hits { hits.extend(rows); }
                        }
                        if tx.send(Update::Files(q, hits, false)).is_err() {
                            break;
                        }
                        notify();
                    }
                })
            });
        }
    }
}
