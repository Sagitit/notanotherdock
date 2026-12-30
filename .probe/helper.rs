
#[cfg(test)]
mod probe {
    use super::*;
    #[test]
    fn probe_helper() {
        let exe = std::path::PathBuf::from(std::env::var("PROBE_EXE").expect("exe"));
        let good = crate::net::get("https://sagitit.pages.dev/wallpapers/bell-mountain-4k.jxl", 40 << 20, "image/*").expect("download");
        let cases: [(&str, Vec<u8>); 6] = [
            ("a real 4K wallpaper", good.clone()),
            ("the same cut in half", good[..good.len() / 2].to_vec()),
            ("junk after the signature", [&[0xFF, 0x0A][..], &[0xAB; 5000][..]].concat()),
            ("20000 wide", include_bytes!("../.probe/too-wide.jxl").to_vec()),
            ("81 million pixels", include_bytes!("../.probe/too-many.jxl").to_vec()),
            ("the little test picture", include_bytes!("../assets/test/corners.jxl").to_vec()),
        ];
        for (name, bytes) in cases {
            let start = std::time::Instant::now();
            let got = apart(&exe, &bytes).map(|b| format!("BMP of {} bytes", b.len()));
            println!("PROBE helper, {name}: {got:?} after {} ms", start.elapsed().as_millis());
        }
    }
}
