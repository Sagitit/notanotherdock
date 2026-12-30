
#[cfg(test)]
mod probe {
    use super::*;
    #[test]
    fn probe_helper() {
        let exe = std::path::PathBuf::from(std::env::var("PROBE_EXE").expect("exe"));
        let good = crate::net::get("https://sagitit.pages.dev/wallpapers/bell-mountain-4k.jxl", 40 << 20, "image/*").expect("download");
        for (name, bytes) in [("4K", good.clone()), ("half", good[..good.len() / 2].to_vec()), ("junk", vec![0xFF, 0x0A, 1, 2, 3]), ("little", include_bytes!("../assets/test/corners.jxl").to_vec())] {
            let start = Instant::now();
            println!("PROBE {name}: {:?} after {} ms", apart(&exe, &bytes).map(|b| b.len()), start.elapsed().as_millis());
        }
    }
}
