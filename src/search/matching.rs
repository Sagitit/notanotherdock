//! Decides how a name fits what was typed: as written, by initials, or with a typo.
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
            4..=7 => 1,
            8..=LONGEST => 2,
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
        // Four letters say little, so only near-complete words count. Shorter names say less.
        if name.len() < 4 || name.len() + usize::from(self.slack) < typed.len() || typed.len() == 4 && name.len() > reach {
            return None;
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
        last[..=width].iter().copied().min().filter(|&n| n <= self.slack)
    }
}

/// Words split at spaces and punctuation.
fn tokens(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty())
}

/// First letters of a name's words, counting the capitals in names such as PowerPoint.
fn initials(name: &str) -> String {
    let mut last = ' ';
    let mut out = String::new();
    for c in name.chars() {
        if c.is_alphabetic() && (!last.is_alphanumeric() || c.is_uppercase() && last.is_lowercase()) {
            out.extend(c.to_lowercase());
        }
        last = c;
    }
    out
}

/// The parts of names such as PowerPoint, in lower case.
fn inner_words(name: &str) -> Vec<String> {
    let mut last = ' ';
    let mut spaced = String::new();
    for c in name.chars() {
        if c.is_uppercase() && last.is_lowercase() {
            spaced.push(' ');
        }
        spaced.push(c);
        last = c;
    }
    if spaced.len() == name.len() {
        return vec![];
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

    /// `terms` holds the name and its aliases in lower case.
    pub(super) fn fit(&self, name: &str, terms: &str) -> Option<Fit> {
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
        let mut inner = None;
        for word in &self.words {
            if terms.contains(&word.text) {
                continue;
            }
            let near = tokens(terms).filter_map(|t| word.edits(t)).min().or_else(|| {
                if word.slack == 0 { return None; }
                inner.get_or_insert_with(|| inner_words(name)).iter().filter_map(|t| word.edits(t)).min()
            });
            if let Some(n) = near {
                edits += n;
            } else if word.stands_for(name) {
                short = true;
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
        self.words.iter().any(|w| w.slack > 0).then(|| {
            self.words.iter().take(6).map(|word| {
                if word.slack == 0 {
                    return vec![word.text.clone()];
                }
                let c = &word.letters;
                // As typed, first two swapped, second and third swapped, first or second letter extra.
                let mut starts: Vec<String> = [
                    vec![c[0], c[1]], vec![c[1], c[0], c[2]], vec![c[0], c[2], c[1]],
                    vec![c[1], c[2], c[3]], vec![c[0], c[2], c[3]],
                ].into_iter().map(String::from_iter).collect();
                starts.sort();
                starts.dedup();
                starts
            }).collect()
        })
    }
}

impl Word {
    fn stands_for(&self, name: &str) -> bool {
        if !(2..=6).contains(&self.letters.len()) || !self.letters.iter().all(|c| c.is_alphabetic()) {
            return false;
        }
        let initials = initials(name);
        initials.starts_with(&self.text) || self.letters.len() > 2 && initials.contains(&self.text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fit(q: &str, name: &str) -> Option<Fit> {
        Typed::new(q).fit(name, &name.to_lowercase())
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
        assert_eq!(edits("fierfix", "Firefox"), None);
    }
    #[test]
    fn a_typo_in_a_half_typed_word_still_fits() {
        assert_eq!(edits("calcual", "Calculator"), Some(1));
        assert_eq!(edits("photsh", "Adobe Photoshop"), Some(1));
    }
    #[test]
    fn short_words_and_numbers_are_taken_as_typed() {
        for (q, name) in [
            ("wrd", "Word"), ("pamt", "Panther notes"), ("cord", "Word"), ("nite", "Notepad"),
            ("form", "For you"), ("budget 2025", "Budget 2026"), ("report v12", "Report v13"), ("***", "Word"), ("", "Word"),
        ] {
            assert_eq!(fit(q, name), None, "{q} for {name}");
        }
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
