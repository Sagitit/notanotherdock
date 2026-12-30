
#[cfg(test)]
mod probe {
    use super::*;
    #[test]
    fn probe() {
        unsafe { let _ = CoInitializeEx(None, COINIT_MULTITHREADED); }
        let items = fetch_list().expect("list");
        println!("PROBE list {} wallpapers, {} with a changing file, {} of them .jxl", items.len(), items.iter().filter(|i| i.days.is_some()).count(), items.iter().filter(|i| i.file.ends_with(".jxl")).count());
        for d in BitmapDecoder::GetDecoderInformationEnumerator().unwrap() {
            for k in d.FileExtensions().unwrap() {
                let k = k.to_string().to_lowercase();
                if k == ".jxl" || k == ".heic" { println!("PROBE Windows has a reader for {k}"); }
            }
        }
        let item = items.iter().find(|i| i.id == "bell-mountain").expect("bell").clone();
        let found = monitors();
        let every = around(&found.iter().map(|m| area(&m.1)).collect::<Vec<_>>());
        let (monitor, r) = found.first().expect("a screen");
        let start = Instant::now();
        let set = put_up(&item, monitor, area(r), every, &Shown { id: item.id.clone(), ..Default::default() });
        println!("PROBE set a gallery wallpaper on {}x{}: {:?} after {} ms", r.right - r.left, r.bottom - r.top, set, start.elapsed().as_millis());
        unsafe {
            let wall: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL).unwrap();
            println!("PROBE Windows' wallpaper is now {}", wall.GetWallpaper(&HSTRING::from(monitor.as_str())).map(|p| p.to_string().unwrap_or_default()).unwrap_or_default());
        }
        let url = item.days.clone().expect("changing file");
        let day = day_item(&url, "Bell").map(|_| "opened").map_err(|e| match e { Refused::Missing(m) => m.words(), Refused::Unreadable => "unreadable" });
        println!("PROBE changing (HEIC) wallpaper: {day:?}");
    }
}
