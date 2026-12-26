//! The site's wallpapers that change through the day: which of its wallpapers have such a file (a
//! .heic), and downloading one.
//!
//! The site's page is where they're listed, so one that's published there is here too. Its host
//! takes no big files, so most come in parts, listed with their checksum in `downloads/parts.json`.

use std::collections::{BTreeMap, HashMap};

use serde::Deserialize;

pub const PAGE_MAX: usize = 1024 * 1024;
const PARTS_MAX: usize = 256 * 1024;
/// One part, or a file that comes whole.
const PART_MAX: usize = 64 * 1024 * 1024;
const FILE_MAX: usize = 200 * 1024 * 1024;

#[derive(Deserialize)]
struct Split {
    parts: Vec<String>,
    sha256: String,
}

/// A name that's safe in an address and on a disk.
fn plain(name: &str) -> bool {
    !name.is_empty() && !name.contains("..") && name.bytes().all(|b| b.is_ascii_alphanumeric() || b" ._-".contains(&b))
}

/// What stands between `before` and the next quote.
fn after<'a>(text: &'a str, before: &str) -> Option<&'a str> {
    text.split_once(before)?.1.split('"').next()
}

/// Each wallpaper on the page (at `base`) that has a changing file: its id and the file's address.
pub fn on_page(page: &str, base: &str) -> BTreeMap<String, String> {
    page.split("<article ")
        .skip(1)
        .filter_map(|rest| {
            let card = rest.split("</article>").next()?;
            let (head, body) = card.split_once('>')?;
            if !head.contains("class=\"wallpaper\"") {
                return None;
            }
            let id = after(head, " id=\"")?;
            let link = after(body, "class=\"mac-file\" href=\"downloads/")?;
            let name = link.replace("%20", " ");
            (plain(&name) && name.ends_with(".heic")).then(|| (id.to_string(), format!("{base}downloads/{}", name.replace(' ', "%20"))))
        })
        .collect()
}

/// The whole file at `url` (an address from `on_page`).
pub fn download(url: &str) -> Result<Vec<u8>, String> {
    let (folder, name) = url.rsplit_once('/').ok_or("no file name")?;
    let name = name.replace("%20", " ");
    let split = crate::net::get(&format!("{folder}/parts.json"), PARTS_MAX, "application/json")
        .ok()
        .and_then(|b| serde_json::from_slice::<HashMap<String, Split>>(&b).ok())
        .and_then(|mut all| all.remove(&name));
    let Some(split) = split else { return crate::net::get(url, PART_MAX, "*/*") };
    let want = crate::update::parse_sha256(&split.sha256).ok_or("the file's checksum can't be read")?;
    let mut bytes = Vec::new();
    for part in &split.parts {
        if !plain(part) || bytes.len() > FILE_MAX {
            return Err("the file's parts are wrong".into());
        }
        bytes.extend(crate::net::get(&format!("{folder}/{part}"), PART_MAX, "*/*")?);
    }
    if crate::update::sha256(bytes.as_slice()) != Some(want) {
        return Err("the file didn't arrive whole".into());
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_says_which_wallpapers_change() {
        let page = r##"<article class="wallpaper" data-collection="x" id="sonic-bloom"><a class="card-download" href="y.png"></a>
            <a class="mac-file" href="downloads/Sonic Bloom.heic" data-split>D</a></article>
            <article class="wallpaper" id="still"><a class="card-download" href="s.png"></a></article>
            <article class="wallpaper" id="chroma"><a class="mac-file" href="downloads/Chroma%20Coil.heic">D</a></article>
            <article class="wallpaper" id="bad"><a class="mac-file" href="downloads/../x.heic">D</a></article>
            <article class="news" id="other"><a class="mac-file" href="downloads/a.heic">D</a></article>"##;
        let found = on_page(page, "https://a.example/w/");
        assert_eq!(found.into_iter().collect::<Vec<_>>(), [
            ("chroma".to_string(), "https://a.example/w/downloads/Chroma%20Coil.heic".to_string()),
            ("sonic-bloom".to_string(), "https://a.example/w/downloads/Sonic%20Bloom.heic".to_string()),
        ]);
    }
}
