# TEMPORARY: notifications come from a text file instead of Windows.
p = "src/notes.rs"; s = open(p, encoding="utf-8").read()
a = "    if listener.GetAccessStatus()? != UserNotificationListenerAccessStatus::Allowed {"; assert s.count(a) == 1
s = s.replace(a, "    if true { return Ok((Some(fake()), Vec::new())); }\n" + a)
a = "for &id in &remove {"; assert s.count(a) == 1
s = s.replace(a, "for &id in &remove { GONE.lock().unwrap().push(id);")
a = 'Some(std::path::Path::new(&std::env::var_os("LOCALAPPDATA")?).join(r"Microsoft\\Windows\\Notifications\\wpndatabase.db-wal"))'; assert s.count(a) == 1
s = s.replace(a, r'Some(std::path::PathBuf::from(r"D:\fake.txt"))')
s += r'''
static GONE: Mutex<Vec<u32>> = Mutex::new(Vec::new());
fn fake() -> Vec<Note> {
    static SEEN: Mutex<Vec<(u32, i64)>> = Mutex::new(Vec::new());
    let mut seen = SEEN.lock().unwrap();
    let mut all: Vec<Note> = std::fs::read_to_string(r"D:\fake.txt").unwrap_or_default().lines().filter_map(|l| {
        let f: Vec<&str> = l.split('\t').collect();
        let id = f.first()?.parse().ok()?;
        if GONE.lock().unwrap().contains(&id) { return None; }
        let time = match seen.iter().find(|x| x.0 == id) { Some(x) => x.1, None => { let t = now() + id as i64; seen.push((id, t)); t } };
        Some(Note { id, app: f[1].into(), aumid: f[2].into(), title: f[3].into(), body: f[4].into(), when: when(time), time, icon: None })
    }).collect();
    all.sort_by_key(|n| std::cmp::Reverse(n.time));
    all
}
'''
open(p, "w", encoding="utf-8").write(s)
