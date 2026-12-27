use super::*;
use std::collections::BTreeSet;

/// Every sentence the code asks for: the literal in each `lang::t`, `nt!`, `tf` and `plural`.
fn asked() -> BTreeSet<String> {
    fn walk(folder: &std::path::Path, out: &mut BTreeSet<String>) {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                if !path.ends_with("lang") {
                    walk(&path, out);
                }
            } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("lang.rs") {
                let code = std::fs::read_to_string(&path).unwrap().replace('\r', "");
                for call in ["lang::t(", "lang::nt!(", "lang::tf(", "lang::plural("] {
                    for (at, _) in code.match_indices(call) {
                        let mut rest = &code[at + call.len()..];
                        if call == "lang::plural(" {
                            // (The count comes first; the sentence is the next literal.)
                            let end = rest.find(';').unwrap_or(rest.len());
                            rest = rest[..end].find('"').map_or("", |q| &rest[q..]);
                        }
                        if let Some(sentence) = literal(rest.trim_start()) {
                            out.insert(sentence);
                        }
                    }
                }
            }
        }
    }
    let mut out = BTreeSet::new();
    walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut out);
    out
}

/// What a Rust string literal at the start of `code` says.
fn literal(code: &str) -> Option<String> {
    let mut chars = code.strip_prefix('"')?.chars();
    let mut out = String::new();
    loop {
        match chars.next()? {
            '"' => return Some(out),
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                'r' => out.push('\r'),
                't' => out.push('\t'),
                'u' => {
                    let hex: String = chars.by_ref().skip(1).take_while(|c| *c != '}').collect();
                    out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                }
                // A line carried on: the break and the next line's indent are left out.
                '\n' => {
                    let rest = chars.as_str().trim_start();
                    chars = rest.chars();
                }
                other => out.push(other),
            },
            c => out.push(c),
        }
    }
}

fn names(s: &str) -> Vec<&str> {
    let mut found: Vec<&str> = gaps(s).map(|g| g.2).collect();
    found.sort_unstable();
    found
}

#[test]
fn every_language_has_every_sentence_and_no_others() {
    let asked = asked();
    assert!(asked.len() > 1000, "only {} sentences found in the code", asked.len());
    let mut wrong = Vec::new();
    for (i, language) in LANGUAGES.iter().enumerate().skip(1) {
        let has = table(i);
        wrong.extend(asked.iter().filter(|s| has.get(s.as_str()).is_none_or(|v| v.is_empty())).map(|s| format!("{}: missing {s:?}", language.code)));
        wrong.extend(has.keys().filter(|s| !asked.contains(**s)).map(|s| format!("{}: not used {s:?}", language.code)));
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

#[test]
fn translations_keep_the_gaps() {
    let mut wrong = Vec::new();
    for (i, language) in LANGUAGES.iter().enumerate().skip(1) {
        for (english, said) in table(i) {
            if english.contains("|{n}") {
                let forms: Vec<&str> = said.split('|').collect();
                let want = match language.code {
                    "ar" => 6,
                    "ru" => 3,
                    "zh" | "ja" => 1,
                    _ => 2,
                };
                if forms.len() != want || forms.iter().any(|f| names(f).iter().any(|n| *n != "n")) {
                    wrong.push(format!("{}: {english:?} wants {want} forms", language.code));
                }
            } else if names(english) != names(said) {
                wrong.push(format!("{}: {english:?} became {said:?}", language.code));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn gaps_fill_where_the_translation_puts_them() {
    assert_eq!(fill("{} of {}", "{} / {}", &[&1, &2]), "1 / 2");
    assert_eq!(fill("Close all {open} {name} windows", "{name}: {open}", &[&3, &"Edge"]), "Edge: 3");
}

#[test]
fn counts_take_their_form() {
    assert_eq!([0, 1, 2, 5, 11, 100, 103].map(|n| form("ar", n)), [0, 1, 2, 3, 4, 5, 3]);
    assert_eq!([1, 2, 5, 11, 21, 22].map(|n| form("ru", n)), [0, 1, 2, 2, 0, 1]);
    assert_eq!([0, 1, 2].map(|n| form("en", n)), [1, 0, 1]);
    assert_eq!([0, 1, 2].map(|n| form("fr", n)), [0, 0, 1]);
}

#[test]
fn windows_languages_are_told_apart() {
    assert_eq!(LANGUAGES[index_of("ar-JO")].code, "ar");
    assert_eq!(LANGUAGES[index_of("pt_BR")].code, "pt");
    assert_eq!(LANGUAGES[index_of("sv-SE")].code, "en");
}
