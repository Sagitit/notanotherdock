//! Local providers plus keyword shortcuts. JSON never contains executable code.
use super::Item;
use crate::config::{self, SearchConfig};
use serde::{Deserialize, Serialize};
use windows::{
    Win32::{Foundation::HWND, UI::WindowsAndMessaging::*},
    core::*,
};

#[derive(Serialize, Deserialize)]
pub(super) struct Shortcut {
    name: String,
    keyword: String,
    url: String,
}

fn directory() -> std::path::PathBuf {
    config::config_dir().join(crate::lang::t("Search add-ons"))
}
pub fn folder() {
    let path = directory();
    if std::fs::create_dir_all(&path).is_ok() {
        crate::apps::launch(&path.to_string_lossy(), "");
    }
}
impl Shortcut {
    fn valid(&self) -> bool {
        let Some(rest) = self.url.strip_prefix("https://") else { return false };
        let Some((host, _)) = rest.split_once('/') else { return false };
        !self.name.trim().is_empty()
            && self.name.len() <= 100
            && !self.keyword.is_empty()
            && self.keyword.len() <= 32
            && self.keyword.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
            && !host.is_empty()
            && host.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-'))
            && self.url.contains("{query}")
            && self.url.len() <= 2048
            && !self.url.contains(['\\', '"'])
            && !self.url.chars().any(char::is_whitespace)
    }
    fn result(&self, q: &str) -> Option<Item> {
        let (key, body) = q.trim().split_once(' ')?;
        if !key.eq_ignore_ascii_case(&self.keyword) || body.trim().is_empty() {
            return None;
        }
        let encoded: String = body
            .trim()
            .bytes()
            .map(|c| {
                if c.is_ascii_alphanumeric() || b"-._~".contains(&c) {
                    (c as char).to_string()
                } else {
                    format!("%{c:02X}")
                }
            })
            .collect();
        let url = self.url.replace("{query}", &encoded);
        Some(Item::new(&format!("{} · {}", self.name, body.trim()), &url, "Shortcut", ""))
    }
}
pub fn create(hwnd: HWND, cfg: &SearchConfig) {
    use std::io::Write;
    let entry = Shortcut {
        name: cfg.addon_name.clone(),
        keyword: cfg.addon_keyword.to_lowercase(),
        url: cfg.addon_url.clone(),
    };
    let msg = if !entry.valid() {
        "Enter a name, a keyword with letters or digits, and an HTTPS address such as https://example.org/search?q={query}."
    } else {
        let path = directory().join(format!("{}.json", entry.keyword));
        let result = std::fs::create_dir_all(directory())
            .and_then(|_| std::fs::File::create_new(path))
            .and_then(|mut f| f.write_all(&serde_json::to_vec_pretty(&entry)?));
        match result {
            Ok(()) => crate::lang::t("Shortcut saved. Type its keyword and a search term in dock search."),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                crate::lang::t("That keyword already exists. Choose a different keyword or edit the JSON in Manage add-ons.")
            }
            Err(_) => crate::lang::t("Could not write the shortcut file."),
        }
    };
    unsafe {
        MessageBoxW(hwnd, &HSTRING::from(msg), &windows::core::HSTRING::from(crate::lang::t("Search add-ons")), MB_OK);
    }
}
pub(super) fn load() -> Vec<Shortcut> {
    std::fs::read_dir(directory())
        .into_iter()
        .flatten()
        .flatten()
        .take(128)
        .filter_map(|f| {
            if !f.file_type().ok()?.is_file() || f.path().extension()? != "json" || f.metadata().ok()?.len() > 8192 {
                return None;
            }
            let shortcut: Shortcut = serde_json::from_slice(&std::fs::read(f.path()).ok()?).ok()?;
            shortcut.valid().then_some(shortcut)
        })
        .collect()
}
pub(super) fn work_terms(q: &str, enabled: bool) -> Option<&str> {
    let (key, body) = q.trim().split_once(' ')?;
    (enabled && ["work", "onedrive", "sharepoint"].iter().any(|k| key.eq_ignore_ascii_case(k)) && !body.trim().is_empty()).then_some(body.trim())
}

pub(super) fn work_link(q: &str) -> Option<Item> {
    Shortcut {
        keyword: "work".into(),
        name: crate::lang::t("Search Microsoft 365").into(),
        url: "https://m365.cloud.microsoft/search/?q={query}".into(),
    }.result(&format!("work {}", work_terms(q, true)?))
}

#[test]
fn work_is_explicit_and_encoded() {
    for prefix in ["work", "OneDrive", "SharePoint"] {
        assert!(work_link(&format!("{prefix} sales report")).unwrap().target.ends_with("?q=sales%20report"));
    }
    assert_eq!(work_terms("work budget", false), None);
    assert_eq!(work_terms("workshop notes", true), None);
    assert_eq!(work_terms("WORK  notes", true), Some("notes"));
    assert!(work_link("work a&b #1").unwrap().target.ends_with("?q=a%26b%20%231"));
}

pub(super) fn result(q: &str, cfg: &SearchConfig, custom: &[Shortcut]) -> Option<Item> {
    if cfg.calculator {
        if let Some(n) = calculate(q) {
            return Some(Item::new(&n, &n, "Calculator", ""));
        }
    }
    if cfg.units {
        if let Some(n) = convert(q) {
            return Some(Item::new(&n, &n, "Conversion", ""));
        }
    }
    custom.iter().find_map(|s| s.result(q))
}
fn number(n: f64) -> Option<String> {
    if !n.is_finite() {
        return None;
    }
    if n.abs() >= 1e14 || (n != 0. && n.abs() < 1e-9) {
        return Some(format!("{n:e}"));
    }
    Some(format!("{n:.10}").trim_end_matches('0').trim_end_matches('.').to_string())
}
struct Parser<'a>(&'a str);
impl Parser<'_> {
    fn eat(&mut self, c: char) -> bool {
        self.0 = self.0.trim_start();
        if let Some(rest) = self.0.strip_prefix(c) {
            self.0 = rest;
            true
        } else {
            false
        }
    }
    fn expr(&mut self, min: u8, depth: u8) -> Option<f64> {
        if depth > 32 {
            return None;
        }
        let mut n = if self.eat('(') {
            let v = self.expr(0, depth + 1)?;
            if !self.eat(')') {
                return None;
            }
            v
        } else if self.eat('-') {
            -self.expr(3, depth + 1)?
        } else {
            let len = self.0.bytes().take_while(|c| c.is_ascii_digit() || *c == b'.').count();
            let v = self.0[..len].parse::<f64>().ok()?;
            self.0 = &self.0[len..];
            v
        };
        loop {
            self.0 = self.0.trim_start();
            let Some(op) = self.0.chars().next() else { break };
            let priority = match op {
                '+' | '-' => 1,
                '*' | '/' => 2,
                '^' => 3,
                '%' => 4,
                _ => break,
            };
            if priority < min {
                break;
            }
            self.eat(op);
            if op == '%' {
                n /= 100.;
                continue;
            }
            let rhs = self.expr(priority + u8::from(op != '^'), depth + 1)?;
            n = match op {
                '+' => n + rhs,
                '-' => n - rhs,
                '*' => n * rhs,
                '/' => n / rhs,
                _ => n.powf(rhs),
            };
            if !n.is_finite() {
                return None;
            }
        }
        Some(n)
    }
}
pub(super) fn calculate(q: &str) -> Option<String> {
    let q = q.trim();
    if q.len() > 256 || !q.contains(['=', '+', '-', '*', '/', '^', '%', '×', '÷']) {
        return None;
    }
    let q = q.strip_prefix('=').unwrap_or(q).replace('×', "*").replace('÷', "/");
    let mut parser = Parser(&q);
    let n = parser.expr(0, 0)?;
    if !parser.0.trim().is_empty() {
        return None;
    }
    number(n)
}
pub(super) fn convert(q: &str) -> Option<String> {
    let q = q.to_lowercase();
    // "10lb" as well as "10 lb".
    let q = q.trim();
    let digits = q.find(|c: char| !(c.is_ascii_digit() || matches!(c, '.' | '-' | '+')))?;
    let value = q[..digits].parse::<f64>().ok()?;
    let parts = q[digits..].split_whitespace().collect::<Vec<_>>();
    let (from, to) = match parts.as_slice() {
        [from, "to" | "in" | "into", to] => (from, to),
        // A number before the target means nothing here: "10lb to 4 kg".
        [from, "to" | "in" | "into", stray, to] if stray.parse::<f64>().is_ok() => (from, to),
        _ => return None,
    };
    let unit = |name: &str| {
        Some(match name {
            "mm" => (0, 0.001, 0.),
            "cm" => (0, 0.01, 0.),
            "m" => (0, 1., 0.),
            "km" => (0, 1000., 0.),
            "mi" => (0, 1609.344, 0.),
            "ft" => (0, 0.3048, 0.),
            "in" => (0, 0.0254, 0.),
            "kg" | "kgs" | "kilo" | "kilos" => (1, 1., 0.),
            "g" => (1, 0.001, 0.),
            "lb" | "lbs" | "pound" | "pounds" => (1, 0.45359237, 0.),
            "oz" => (1, 0.028349523125, 0.),
            "c" => (2, 1., 0.),
            "f" => (2, 5. / 9., 32.),
            "k" => (2, 1., 273.15),
            _ => return None,
        })
    };
    let (a, scale, offset) = unit(from)?;
    let (b, target, bias) = unit(to)?;
    if a != b {
        return None;
    }
    let to = match *to { "kgs" | "kilo" | "kilos" => "kg", "pound" | "pounds" => "lb", other => other };
    Some(format!("{} {to}", number((value - offset) * scale / target + bias)?))
}

#[test]
fn shortcut_only_expands_an_explicit_keyword() {
    let mut s = Shortcut {
        name: "Docs".into(),
        keyword: "d".into(),
        url: "https://example.org/?q={query}".into(),
    };
    assert!(s.valid());
    assert_eq!(s.result("d a & b").unwrap().target, "https://example.org/?q=a%20%26%20b");
    assert!(s.result("a & b").is_none());
    s.url = "file:///bad/{query}".into();
    assert!(!s.valid());
}
