//! The dock's own words in ten languages. The English sentence in the code is the key; each other
//! language is one file under `lang/`, a line per sentence: English, a tab, the translation.
//! A test fails when a language misses one.
//!
//! `t("…")` gives a sentence in the language in use, `nt("…")` only marks one that is translated
//! later (in tables and constants), `tf` fills in names and numbers and `plural` picks the form a
//! count takes.

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};
use windows::core::{PCWSTR, w};

/// A language the dock speaks: its code in settings, its own name, the locale its letters are
/// drawn for, and its file.
pub struct Language {
    pub code: &'static str,
    pub name: &'static str,
    pub locale: PCWSTR,
    table: &'static str,
}

/// English comes first: it is the key, so it has no file.
pub const LANGUAGES: [Language; 10] = [
    Language { code: "en", name: "English", locale: w!("en-us"), table: "" },
    Language { code: "ar", name: "العربية", locale: w!("ar-sa"), table: include_str!("lang/ar.tsv") },
    Language { code: "zh", name: "中文（简体）", locale: w!("zh-cn"), table: include_str!("lang/zh.tsv") },
    Language { code: "es", name: "Español", locale: w!("es-es"), table: include_str!("lang/es.tsv") },
    Language { code: "hi", name: "हिन्दी", locale: w!("hi-in"), table: include_str!("lang/hi.tsv") },
    Language { code: "fr", name: "Français", locale: w!("fr-fr"), table: include_str!("lang/fr.tsv") },
    Language { code: "pt", name: "Português (Brasil)", locale: w!("pt-br"), table: include_str!("lang/pt.tsv") },
    Language { code: "de", name: "Deutsch", locale: w!("de-de"), table: include_str!("lang/de.tsv") },
    Language { code: "ru", name: "Русский", locale: w!("ru-ru"), table: include_str!("lang/ru.tsv") },
    Language { code: "ja", name: "日本語", locale: w!("ja-jp"), table: include_str!("lang/ja.tsv") },
];

static NOW: AtomicU8 = AtomicU8::new(0);

/// Which of [`LANGUAGES`] a Windows language id or tag ("ar-JO") means; English for any other.
pub fn index_of(tag: &str) -> usize {
    let primary = tag.split(['-', '_']).next().unwrap_or("").to_ascii_lowercase();
    LANGUAGES.iter().position(|l| l.code == primary).unwrap_or(0)
}

/// The language Windows shows itself in.
fn windows_language() -> usize {
    // The first part of a language id names the language; the rest the country.
    match unsafe { windows::Win32::Globalization::GetUserDefaultUILanguage() } & 0x3ff {
        0x01 => index_of("ar"),
        0x04 => index_of("zh"),
        0x0a => index_of("es"),
        0x39 => index_of("hi"),
        0x0c => index_of("fr"),
        0x16 => index_of("pt"),
        0x07 => index_of("de"),
        0x19 => index_of("ru"),
        0x11 => index_of("ja"),
        _ => 0,
    }
}

/// Uses the language chosen in Settings ("" or "system": Windows' own). True when it changed.
pub fn choose(setting: &str) -> bool {
    let now = match setting {
        "" | "system" => windows_language(),
        code => index_of(code),
    };
    NOW.swap(now as u8, Ordering::Relaxed) != now as u8
}

pub fn current() -> &'static Language {
    &LANGUAGES[NOW.load(Ordering::Relaxed) as usize]
}

/// The locale text is laid out for, so each script gets its own Windows font and shapes.
pub fn locale() -> PCWSTR {
    current().locale
}

/// The small arrow that says there's more: it points the way the language reads on.
pub fn more() -> &'static str {
    if rtl() { "\u{E76B}" } else { "\u{E76C}" }
}

/// The language in use reads from right to left.
pub fn rtl() -> bool {
    current().code == "ar"
}

fn unescape(s: &'static str) -> &'static str {
    if !s.contains('\\') {
        return s;
    }
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some(other) => out.push(other),
                None => out.push('\\'),
            },
            c => out.push(c),
        }
    }
    Box::leak(out.into_boxed_str())
}

fn parse(table: &'static str) -> HashMap<&'static str, &'static str> {
    table
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once('\t'))
        .map(|(key, value)| (unescape(key), unescape(value)))
        .collect()
}

fn table(language: usize) -> &'static HashMap<&'static str, &'static str> {
    static TABLES: [OnceLock<HashMap<&'static str, &'static str>>; 10] = [const { OnceLock::new() }; 10];
    TABLES[language].get_or_init(|| parse(LANGUAGES[language].table))
}

/// `english` in the language in use; `english` itself when that has no words for it.
///
/// Where one English word means two things, the code says which after `##` ("Clear##sky"): each
/// has its own line in the files, and English shows the word alone.
pub fn t(english: &str) -> &str {
    let plain = || english.split("##").next().unwrap_or(english);
    match NOW.load(Ordering::Relaxed) as usize {
        0 => plain(),
        language => table(language).get(english).copied().unwrap_or_else(plain),
    }
}

/// The sentence `said` is the translation of, in the language in use; none in English.
pub fn english_of(said: &str) -> Option<&'static str> {
    match NOW.load(Ordering::Relaxed) as usize {
        0 => None,
        language => table(language).iter().find(|(_, v)| **v == said).map(|(k, _)| *k),
    }
}

/// Marks a sentence for translation where it can't be translated yet (a constant): [`t`] it
/// where it is shown. (A macro, so tables of them stay constants.)
macro_rules! nt {
    ($english:literal) => {
        $english
    };
}
pub(crate) use nt;

/// The gaps of a sentence: where each starts and ends, and the name in it ("" for `{}`).
fn gaps(s: &str) -> impl Iterator<Item = (usize, usize, &str)> {
    let mut from = 0;
    std::iter::from_fn(move || {
        let open = from + s[from..].find('{')?;
        let close = open + s[open..].find('}')?;
        from = close + 1;
        Some((open, close + 1, &s[open + 1..close]))
    })
}

fn fill(english: &str, said: &str, args: &[&dyn Display]) -> String {
    // A named gap takes the value that stands where its name does in English, wherever the
    // translation puts it; plain ones are filled in order.
    let names: Vec<&str> = gaps(english).map(|g| g.2).collect();
    let mut out = String::with_capacity(said.len() + 16);
    let (mut done, mut plain) = (0, 0);
    for (start, end, name) in gaps(said) {
        out.push_str(&said[done..start]);
        done = end;
        let at = if name.is_empty() {
            plain += 1;
            Some(plain - 1)
        } else {
            names.iter().position(|n| *n == name)
        };
        match at.and_then(|i| args.get(i)) {
            Some(value) => {
                let _ = std::fmt::Write::write_fmt(&mut out, format_args!("{value}"));
            }
            None => out.push_str(&said[start..end]),
        }
    }
    out.push_str(&said[done..]);
    out
}

/// [`t`] with its gaps (`{}` or `{name}`) filled, in the order they stand in `english`.
pub fn tf(english: &str, args: &[&dyn Display]) -> String {
    fill(english, t(english), args)
}

/// Which form `n` takes, of the forms a language's file gives (split by `|`), after Unicode's
/// plural rules for whole numbers.
fn form(language: &str, n: u64) -> usize {
    let (ten, hundred) = (n % 10, n % 100);
    match language {
        // zero, one, two, few, many, other
        "ar" => match n {
            0 => 0,
            1 => 1,
            2 => 2,
            _ if (3..=10).contains(&hundred) => 3,
            _ if hundred >= 11 => 4,
            _ => 5,
        },
        // one, few, many
        "ru" => {
            if ten == 1 && hundred != 11 {
                0
            } else if (2..=4).contains(&ten) && !(12..=14).contains(&hundred) {
                1
            } else {
                2
            }
        }
        "zh" | "ja" => 0,
        "fr" | "hi" | "pt" => usize::from(n > 1),
        _ => usize::from(n != 1),
    }
}

/// A sentence about `n` things. The key is the English pair "one thing|{n} things"; each
/// language gives as many forms as it has, and `{n}` is where the number goes.
pub fn plural(n: usize, english: &str) -> String {
    let said = t(english);
    // (A table without this one falls back to English, which counts its own way.)
    let language = if said == english { "en" } else { current().code };
    let forms: Vec<&str> = said.split('|').collect();
    let chosen = forms.get(form(language, n as u64)).or(forms.last()).copied().unwrap_or("");
    chosen.replace("{n}", &n.to_string())
}

#[cfg(test)]
mod tests;
