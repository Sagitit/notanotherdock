//! Decides how a name fits what was typed: as written, by the starts of its words, or with a typo.
//! Pure text comparison on this PC. Nothing here reads files or goes online.

/// How well one result fits. The caller decides the order between them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Fit {
    /// Every typed word is there. 0 same name, 1 name starts with it, 2 name contains it, 3 anywhere.
    Literal(u8),
    Initials,
    /// `edits` letters are off. `lead` means the name starts with the first typed word.
    Typo { edits: u8, lead: bool },
}

pub(super) struct Typed {
    text: String,
    /// Letters and digits only, to match "visualstudio" with "Visual Studio".
    joined: String,
    words: Vec<Word>,
}

/// Longer words are matched as typed only.
const LONGEST: usize = 32;

struct Word {
    text: String,
    letters: Vec<char>,
    /// Edits allowed. Short words and numbers have too many near neighbours to guess at.
    slack: u8,
}

impl Word {
    fn new(text: &str) -> Self {
        let letters: Vec<_> = text.chars().collect();
        let slack = match letters.len() {
            _ if letters.iter().any(|c| c.is_numeric()) => 0,
            3..=6 => 1,
            7..=LONGEST => 2,
            _ => 0,
        };
        Self { text: text.into(), letters, slack }
    }

    /// Fewest edits to the start of `token`, so a word still being typed fits too.
    fn edits(&self, token: &str) -> Option<u8> {
        if token.starts_with(&self.text) {
            return Some(0);
        }
        if self.slack == 0 {
            return None;
        }
        let typed = &self.letters[..];
        let reach = typed.len() + usize::from(self.slack);
        let mut buffer = [' '; LONGEST + 3];
        let mut length = 0;
        for (slot, c) in buffer[..=reach].iter_mut().zip(token.chars()) {
            *slot = c;
            length += 1;
        }
        let name = &buffer[..length];
        if name.len() < typed.len().min(4) || name.len() + usize::from(self.slack) < typed.len() {
            return None;
        }
        // Up to four letters say little, so they have to stand for a whole word. The start of a
        // longer one is only a loose guess, and only if nothing but the last letter is off.
        let loose = typed.len() == 4 && typed[..3] == name[..3];
        if typed.len() <= 4 && name.len() > reach {
            return loose.then_some(2);
        }
        // People rarely miss the first letter. In a short word another one means another word.
        if typed.len() < 6 && typed[0] != name[0] && !(name.len() > 1 && typed[0] == name[1] && typed[1] == name[0]) {
            return None;
        }
        // Edit distance where swapping two neighbours counts once.
        let width = name.len().min(reach);
        let mut before = [0u8; LONGEST + 3];
        let mut last: [u8; LONGEST + 3] = std::array::from_fn(|i| i as u8);
        for i in 1..=typed.len() {
            let mut row = [i as u8; LONGEST + 3];
            for j in 1..=width {
                let same = typed[i - 1] == name[j - 1];
                row[j] = (last[j] + 1).min(row[j - 1] + 1).min(last[j - 1] + u8::from(!same));
                if i > 1 && j > 1 && typed[i - 1] == name[j - 2] && typed[i - 2] == name[j - 1] {
                    row[j] = row[j].min(before[j - 2] + 1);
                }
            }
            if row[..=width].iter().all(|&n| n > self.slack) {
                return None;
            }
            before = last;
            last = row;
        }
        if typed.len() <= 4 {
            return if last[width] <= self.slack { Some(last[width]) } else { loose.then_some(2) };
        }
        last[..=width].iter().copied().min().filter(|&n| n <= self.slack && (n < 2 || typed[0] == name[0]))
    }
}

/// Words split at spaces and punctuation.
fn tokens(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty())
}

/// Whether `typed` runs the starts of neighbouring words together, such as "vsc" or "tasman".
fn runs_together(typed: &str, words: &[String], used: usize) -> bool {
    if typed.is_empty() {
        return used > 1;
    }
    let Some((word, rest)) = words.split_first() else { return false };
    let shared = typed.chars().zip(word.chars()).take_while(|(a, b)| a == b).count();
    typed.char_indices().map(|(i, c)| i + c.len_utf8()).take(shared)
        .any(|end| runs_together(&typed[end..], rest, used + 1))
}

/// The words of a name in lower case, with names such as PowerPoint split at the capitals.
fn name_words(name: &str) -> Vec<String> {
    let mut last = ' ';
    let mut spaced = String::new();
    for c in name.chars() {
        if c.is_uppercase() && last.is_lowercase() {
            spaced.push(' ');
        }
        spaced.push(c);
        last = c;
    }
    tokens(&spaced.to_lowercase()).map(String::from).collect()
}

impl Typed {
    pub(super) fn new(q: &str) -> Self {
        // A pasted sentence isn't a name. The cap keeps every keystroke cheap.
        let text: String = q.trim().chars().take(128).collect::<String>().to_lowercase();
        let words: Vec<_> = tokens(&text).map(Word::new).collect();
        let joined = words.iter().map(|w| w.text.as_str()).collect();
        Self { text, joined, words }
    }

    /// Three letters alone resemble too many file names to guess from. Apps are few.
    fn guesses(&self, word: &Word, file: bool) -> bool {
        word.slack > 0 && !(file && word.letters.len() < 4 && self.words.len() == 1)
    }

    /// Whether a word of the name or its aliases starts with the first typed word. Letters
    /// in the middle of a word are too weak a sign that the spelling was right.
    pub(super) fn starts_a_word(&self, terms: &str) -> bool {
        self.words.first().is_none_or(|w| tokens(terms).any(|t| t.starts_with(&w.text)))
    }

    /// `terms` holds the name and its aliases in lower case. Files don't match by initials.
    pub(super) fn fit(&self, name: &str, terms: &str, file: bool) -> Option<Fit> {
        if self.text.is_empty() {
            return None;
        }
        if self.text.split_whitespace().all(|w| terms.contains(w)) {
            let name = name.to_lowercase();
            return Some(Fit::Literal(if name == self.text {
                0
            } else if name.starts_with(&self.text) {
                1
            } else if name.contains(&self.text) {
                2
            } else {
                3
            }));
        }
        if self.words.is_empty() {
            return None;
        }
        let mut edits = 0;
        let mut short = false;
        let mut parts = None;
        for word in &self.words {
            if terms.contains(&word.text) {
                continue;
            }
            if !file && word.stands_for(parts.get_or_insert_with(|| name_words(name))) {
                short = true;
                continue;
            }
            let near = self.guesses(word, file).then(|| {
                let long = word.letters.len() > 3;
                tokens(terms).filter(|_| long).filter_map(|t| word.edits(t)).min().filter(|&n| n < 2).or_else(|| {
                    let parts = parts.get_or_insert_with(|| name_words(name)).iter().map(String::as_str);
                    parts.chain(tokens(terms).filter(|_| long)).filter_map(|t| word.edits(t)).min()
                })
            }).flatten();
            if let Some(n) = near {
                edits += n;
            } else {
                return self.joins(terms).then_some(Fit::Literal(3));
            }
        }
        if edits == 0 {
            return Some(if short { Fit::Initials } else { Fit::Literal(3) });
        }
        if self.joins(terms) {
            return Some(Fit::Literal(3));
        }
        let lead = name.to_lowercase();
        let lead = tokens(&lead).next().is_some_and(|t| self.words[0].edits(t).is_some());
        Some(Fit::Typo { edits, lead })
    }

    fn joins(&self, terms: &str) -> bool {
        self.joined.chars().count() >= 5 && tokens(terms).collect::<String>().contains(&self.joined)
    }

    /// Word starts for a wider look in the Windows index, which can't match typos itself.
    /// A name has to begin a word with one start from every group. None if no word may be guessed.
    pub(super) fn index_groups(&self) -> Option<Vec<Vec<String>>> {
        self.words.iter().any(|w| self.guesses(w, true)).then(|| {
            self.words.iter().take(6).map(|word| {
                if word.slack == 0 {
                    return vec![word.text.clone()];
                }
                let c = &word.letters;
                // As typed, first two swapped, second and third swapped, first or second letter extra.
                let mut starts: Vec<String> = [
                    vec![c[0], c[1]], vec![c[1], c[0], c[2]], vec![c[0], c[2], c[1]],
                    c[1..].iter().copied().take(3).collect(), [c[0]].into_iter().chain(c[2..].iter().copied().take(2)).collect(),
                ].into_iter().map(String::from_iter).collect();
                starts.sort();
                starts.dedup();
                starts
            }).collect()
        })
    }
}

impl Word {
    fn stands_for(&self, parts: &[String]) -> bool {
        if !(2..=8).contains(&self.letters.len()) || !self.letters.iter().all(|c| c.is_alphabetic()) {
            return false;
        }
        // Two letters have to be the first ones of the name.
        let last = if self.letters.len() == 2 { 1 } else { parts.len() };
        (0..last.min(parts.len())).any(|i| runs_together(&self.text, &parts[i..], 0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fit(q: &str, name: &str) -> Option<Fit> {
        Typed::new(q).fit(name, &name.to_lowercase(), false)
    }
    fn fit_file(q: &str, name: &str) -> Option<Fit> {
        Typed::new(q).fit(name, &name.to_lowercase(), true)
    }
    fn edits(q: &str, name: &str) -> Option<u8> {
        match fit(q, name) {
            Some(Fit::Typo { edits, .. }) => Some(edits),
            _ => None,
        }
    }
    #[test]
    fn one_wrong_missing_extra_or_swapped_letter_is_a_typo() {
        for (q, name) in [
            ("exel", "Excel"), ("ecxel", "Excel"), ("excell", "Excel"), ("excwl", "Excel"),
            ("wrod", "Word"), ("chorme", "Google Chrome"), ("firfox", "Firefox"), ("outlok", "Outlook (classic)"),
            ("powr point", "PowerPoint"), ("power pont", "PowerPoint"), ("ntoepad", "Notepad"), ("setings", "Display settings"),
            ("budegt 2026", "Budget-2026.xlsx"), ("2026 budegt", "Budget 2026.xlsx"), ("مرحبت", "مرحبا بكم.docx"),
        ] {
            assert_eq!(edits(q, name), Some(1), "{q} for {name}");
        }
    }
    #[test]
    fn long_words_allow_two() {
        assert_eq!(edits("calcualtro", "Calculator"), Some(2));
        assert_eq!(edits("fierfix", "Firefox"), Some(2));
        assert_eq!(edits("exsel", "Excel"), Some(1));
        assert_eq!(edits("exsell", "Excel"), None);
        // Two slips with another first letter is another word.
        assert_eq!(edits("meeting", "Sound settings"), None);
    }
    #[test]
    fn a_typo_in_a_half_typed_word_still_fits() {
        assert_eq!(edits("calcual", "Calculator"), Some(1));
        assert_eq!(edits("photsh", "Adobe Photoshop"), Some(1));
    }
    #[test]
    fn short_words_and_numbers_are_taken_as_typed() {
        for (q, name) in [
            ("wd", "Word"), ("zin", "Zendesk"), ("cord", "Word"), ("wrd", "Lord"), ("form", "For you"), ("budget 2025", "Budget 2026"), ("report v12", "Report v13"), ("***", "Word"), ("", "Word"),
        ] {
            assert_eq!(fit(q, name), None, "{q} for {name}");
        }
    }
    #[test]
    fn three_letters_may_miss_one_in_a_short_app_name() {
        for (q, name) in [("tak manager", "Task Manager"), ("zin", "Zen Browser"), ("wrd", "Word"), ("tsak manger", "Task Manager")] {
            assert!(edits(q, name).is_some(), "{q} for {name}");
        }
        for (q, name) in [("doc", "Shut down"), ("tax", "Text size"), ("may", "Maps")] {
            assert_eq!(fit(q, name), None, "{q} for {name}");
        }
        // Aliases are too many to guess at with three letters.
        assert_eq!(Typed::new("zin").fit("Date and time", "date and time time zone|clock", false), None);
        // A file needs a second word to back it up.
        assert_eq!(fit_file("zin", "zen garden.jpg"), None);
        assert!(matches!(fit_file("tak list", "Task list.docx"), Some(Fit::Typo { .. })));
    }
    #[test]
    fn a_wrong_last_letter_still_finds_a_half_typed_app() {
        assert_eq!(edits("chrd", "Google Chrome"), Some(2));
        assert_eq!(edits("nite", "Notepad"), None);
    }
    #[test]
    fn starts_of_words_run_together() {
        for (q, name) in [("chrd", "Chrome Remote Desktop"), ("tasman", "Task Manager"), ("viscode", "Visual Studio Code")] {
            assert_eq!(fit(q, name), Some(Fit::Initials), "{q} for {name}");
        }
        assert_eq!(fit("tmk", "Task Manager"), None);
    }
    #[test]
    fn text_as_written_is_never_called_a_typo() {
        for (q, name, level) in [
            ("word", "Word", 0), ("exc", "Excel", 1), ("cel", "Excel", 2), ("code visual", "Visual Studio Code", 3),
            ("budget-2026", "Budget 2026.xlsx", 3), ("visualstudio", "Visual Studio Code", 3), ("note pad", "Notepad", 3),
        ] {
            assert_eq!(fit(q, name), Some(Fit::Literal(level)), "{q} for {name}");
        }
    }
    #[test]
    fn initials() {
        for (q, name) in [
            ("vsc", "Visual Studio Code"), ("vs", "Visual Studio Code"), ("vs code", "Visual Studio Code"),
            ("pp", "PowerPoint"), ("gpe", "Local Group Policy Editor"),
        ] {
            assert_eq!(fit(q, name), Some(Fit::Initials), "{q} for {name}");
        }
        assert_eq!(fit("sc", "Visual Studio Code"), None);
        assert_eq!(fit("v", "Studio Vision"), Some(Fit::Literal(2)));
    }
    #[test]
    fn the_name_starting_with_the_word_is_noted() {
        assert_eq!(fit("exel", "Excel"), Some(Fit::Typo { edits: 1, lead: true }));
        assert_eq!(fit("exel", "Old Excel"), Some(Fit::Typo { edits: 1, lead: false }));
    }
    #[test]
    fn index_lookup_covers_early_slips_and_keeps_short_words() {
        let groups = Typed::new("ubdget of 2026").index_groups().unwrap();
        assert_eq!(groups.len(), 3);
        assert!(groups[0].iter().any(|p| "budget".starts_with(p.as_str())));
        assert_eq!(groups[1..], [vec!["of".to_string()], vec!["2026".to_string()]]);
        for typed in ["bbudget", "buudget", "budgte", "bduget", "bufget"] {
            let groups = Typed::new(typed).index_groups().unwrap();
            assert!(groups[0].iter().any(|p| "budget".starts_with(p.as_str())), "{typed}");
        }
        assert!(Typed::new("of 2026").index_groups().is_none());
        assert!(Typed::new("a'b\"*").index_groups().is_none());
    }
}
