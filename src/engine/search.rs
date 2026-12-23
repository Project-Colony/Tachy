//! The search: every word must be there, in any order and inside other words.
//! Capitals and accents do not count, so "foret" finds "Forêt". A word such as
//! "/image" asks for a kind of card.

use super::card::{Card, CardId, Face};
use super::recognise::is_shown;
use std::collections::HashMap;
use std::ops::Range;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// What can be asked for instead of a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Filter {
    Picture,
    Link,
    Files,
    Colour,
    Pinned,
}

/// In both languages, without accents. Only the exact word counts: "/home" is a
/// text like any other.
const FILTERS: [(&str, Filter); 11] = [
    ("/image", Filter::Picture),
    ("/link", Filter::Link),
    ("/lien", Filter::Link),
    ("/file", Filter::Files),
    ("/fichier", Filter::Files),
    ("/colour", Filter::Colour),
    ("/color", Filter::Colour),
    ("/couleur", Filter::Colour),
    ("/pinned", Filter::Pinned),
    ("/epinglee", Filter::Pinned),
    ("/epingle", Filter::Pinned),
];

impl Filter {
    fn keeps(self, card: &Card) -> bool {
        match self {
            Self::Picture => matches!(card.face, Face::Picture { .. }),
            Self::Link => matches!(card.face, Face::Link { .. }),
            Self::Files => matches!(card.face, Face::Files { .. }),
            Self::Colour => matches!(card.face, Face::Colour { .. }),
            Self::Pinned => card.pinned,
        }
    }
}

/// What was typed, understood.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Query {
    /// Folded.
    words: Vec<String>,
    /// A card is of one of these kinds, if there are any.
    kinds: Vec<Filter>,
    is_pinned: bool,
}

impl Query {
    pub fn read(typed: &str) -> Self {
        let mut query = Self::default();
        let typed = folded(typed);
        let mut typed = typed.as_str();
        // The start of "/image" is not a text to look for. The cards stay until it
        // is known what is meant.
        if let Some(rest) = without_a_started_filter(typed) {
            typed = rest;
        }
        for word in typed.split_whitespace() {
            match FILTERS.iter().find(|(name, _)| *name == word) {
                Some((_, Filter::Pinned)) => query.is_pinned = true,
                Some((_, kind)) => query.kinds.push(*kind),
                None => query.words.push(word.to_string()),
            }
        }
        query
    }

    /// Whether it asks for kinds of cards, and for no word.
    pub fn is_only_a_filter(&self) -> bool {
        self.words.is_empty() && (self.is_pinned || !self.kinds.is_empty())
    }

    pub fn words(&self) -> &[String] {
        &self.words
    }

    /// Whether this name has every word.
    pub fn is_in_name(&self, name: &str) -> bool {
        !self.words.is_empty() && self.missing_in([name].into_iter()).is_none()
    }

    /// Whether the card is of a kind that was asked for.
    pub fn keeps(&self, card: &Card) -> bool {
        (!self.is_pinned || card.pinned)
            && (self.kinds.is_empty() || self.kinds.iter().any(|kind| kind.keeps(card)))
    }

    /// The first word that none of these texts has.
    pub fn missing_in<'a>(&self, texts: impl Iterator<Item = &'a str>) -> Option<&str> {
        if self.words.is_empty() {
            return None;
        }
        let texts: Vec<String> = texts.map(folded).collect();
        self.words
            .iter()
            .find(|word| !texts.iter().any(|text| text.contains(word.as_str())))
            .map(String::as_str)
    }

    /// Where the words are in `text`, in its own bytes, in order and without
    /// overlap.
    pub fn marks(&self, text: &str) -> Vec<Range<usize>> {
        if self.words.is_empty() {
            return Vec::new();
        }
        let folded = Folded::of(text);
        let mut marks: Vec<Range<usize>> = self
            .words
            .iter()
            .flat_map(|word| folded.text.match_indices(word.as_str()))
            .map(|(start, word)| folded.original(text, start..start + word.len()))
            .collect();
        marks.sort_by_key(|mark| mark.start);
        let mut joined: Vec<Range<usize>> = Vec::with_capacity(marks.len());
        for mark in marks {
            match joined.last_mut() {
                Some(last) if mark.start <= last.end => last.end = last.end.max(mark.end),
                _ => joined.push(mark),
            }
        }
        joined
    }
}

/// Whether the word at the end of the search starts as a filter does: the names
/// of the filters are worth a line then.
pub fn starts_a_filter(typed: &str) -> bool {
    without_a_started_filter(&folded(typed)).is_some()
}

/// What comes before the start of a filter, if there is one at the end.
fn without_a_started_filter(typed: &str) -> Option<&str> {
    let start = typed
        .rfind(char::is_whitespace)
        .map_or(0, |space| space + 1);
    let last = &typed[start..];
    let starts = |(name, _): &(&str, Filter)| name.starts_with(last);
    let is_whole = |(name, _): &(&str, Filter)| *name == last;
    let is_start =
        last.starts_with('/') && FILTERS.iter().any(starts) && !FILTERS.iter().any(is_whole);
    is_start.then(|| &typed[..start])
}

/// What the search can find of a card, apart from its kind.
#[derive(Debug, Clone, Default)]
pub struct Words<'a> {
    /// The text, or the names of the files.
    pub content: &'a str,
    /// It goes on after that.
    pub is_cut: bool,
    /// The one that the user gave to the card.
    pub name: &'a str,
    /// Of the page of a browser.
    pub title: &'a str,
    pub address: &'a str,
    /// The name of the program.
    pub source: &'a str,
}

#[derive(Debug, Clone)]
struct Entry {
    content: Folded,
    /// The start of the original, for what a card shows of it.
    original: Box<str>,
    /// Name, title, address and source, each with its original.
    others: [(Folded, Box<str>); 4],
}

impl Entry {
    fn has(&self, word: &str) -> bool {
        self.content.text.contains(word)
            || self
                .others
                .iter()
                .any(|(other, _)| other.text.contains(word))
    }
}

/// The words of every card, kept in memory while the hand is open.
#[derive(Debug, Clone, Default)]
pub struct Index {
    entries: HashMap<CardId, Entry>,
    has_unread_ends: bool,
}

/// Around a match, in bytes: what an extract shows before it on its line, and in
/// all.
const BEFORE: usize = 24;
const EXTRACT: usize = 1500;
/// A card shows the first lines of a text, of about this many letters each. A
/// match on one of them needs no extract.
const LINE: usize = 17;
const LINES: usize = 4;

impl Index {
    pub fn add(&mut self, card: CardId, words: &Words<'_>) {
        let part = |text: &str| (Folded::of(text), text.into());
        let entry = Entry {
            content: Folded::of(words.content),
            original: words.content.into(),
            others: [words.name, words.title, words.address, words.source].map(part),
        };
        self.entries.insert(card, entry);
        self.has_unread_ends |= words.is_cut;
    }

    /// Whether the end of a text was left out.
    pub fn has_unread_ends(&self) -> bool {
        self.has_unread_ends
    }

    /// Whether the card has every word. One that is not known yet is new, and
    /// has none.
    pub fn has(&self, card: CardId, query: &Query) -> bool {
        query.words.is_empty()
            || self
                .entries
                .get(&card)
                .is_some_and(|entry| query.words.iter().all(|word| entry.has(word)))
    }

    /// The part of a text around the first word that is found in it. `None` when
    /// the start of the text shows it.
    pub fn extract(&self, card: CardId, query: &Query) -> Option<String> {
        let entry = self.entries.get(&card)?;
        let first = query
            .words
            .iter()
            .filter_map(|word| Some((entry.content.text.find(word.as_str())?, word.len())))
            .min()?;
        let text = &*entry.original;
        let at = entry
            .content
            .original(text, first.0..first.0 + first.1)
            .start;
        let before: usize = text[..at]
            .split('\n')
            .map(|line| 1 + line.len() / LINE)
            .sum();
        if before <= LINES {
            return None;
        }
        let line = text[..at].rfind('\n').map_or(0, |end| end + 1);
        let start = if at - line <= BEFORE {
            line
        } else {
            // After a space, or a word would lose its start.
            let from = text.floor_char_boundary(at - BEFORE);
            text[from..at]
                .char_indices()
                .find(|(_, letter)| letter.is_whitespace())
                .map_or(from, |(space, letter)| from + space + letter.len_utf8())
        };
        let end = text.floor_char_boundary(start + EXTRACT);
        let shown = text[start..end].chars();
        Some(
            "…"
                .chars()
                .chain(shown.filter(|sign| is_shown(*sign)))
                .collect(),
        )
    }

    /// The line that has the first of these words, in anything that is known of
    /// the card.
    pub fn line_with(&self, card: CardId, word: &str) -> Option<&str> {
        let entry = self.entries.get(&card)?;
        let whole = [(&entry.content, &entry.original)];
        let others = entry.others.iter().map(|(folded, text)| (folded, text));
        whole.into_iter().chain(others).find_map(|(folded, text)| {
            let at = folded.text.find(word)?;
            let at = folded.original(text, at..at + word.len()).start;
            let start = text[..at].rfind('\n').map_or(0, |end| end + 1);
            text[start..].lines().next().map(str::trim)
        })
    }
}

/// A text without capitals and accents, and the way back to the original.
#[derive(Debug, Clone, Default)]
struct Folded {
    text: String,
    /// From time to time, a place in `text` and the same place in the original.
    steps: Vec<(usize, usize)>,
}

/// Between two steps, in bytes of the folded text.
const STEP: usize = 256;

impl Folded {
    fn of(original: &str) -> Self {
        let mut folded = Self {
            text: String::with_capacity(original.len()),
            steps: Vec::new(),
        };
        let mut next = 0;
        for (at, letter) in original.char_indices() {
            if folded.text.len() >= next {
                folded.steps.push((folded.text.len(), at));
                next = folded.text.len() + STEP;
            }
            fold(letter, &mut folded.text);
        }
        folded
    }

    /// The place in the original of a part of the folded text: whole letters,
    /// with the accents that follow them.
    fn original(&self, original: &str, part: Range<usize>) -> Range<usize> {
        let step = self
            .steps
            .partition_point(|(place, _)| *place <= part.start);
        let Some((mut place, from)) = step.checked_sub(1).map(|step| self.steps[step]) else {
            return 0..0;
        };
        let mut start = from;
        let mut end = from;
        let mut letters = String::new();
        for (at, letter) in original[from..].char_indices() {
            letters.clear();
            fold(letter, &mut letters);
            if place >= part.end && !letters.is_empty() {
                break;
            }
            if place <= part.start && !letters.is_empty() {
                start = from + at;
            }
            place += letters.len();
            end = from + at + letter.len_utf8();
        }
        start..end
    }
}

fn folded(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());
    text.chars().for_each(|letter| fold(letter, &mut folded));
    folded
}

fn fold(letter: char, folded: &mut String) {
    if letter.is_ascii() {
        folded.push(letter.to_ascii_lowercase());
        return;
    }
    for part in letter.nfkd().filter(|part| !is_combining_mark(*part)) {
        match part {
            'œ' | 'Œ' => folded.push_str("oe"),
            'æ' | 'Æ' => folded.push_str("ae"),
            'ß' | 'ẞ' => folded.push_str("ss"),
            // What a keyboard types where a text has the printed sign.
            '’' => folded.push('\''),
            // It holds a word together on a card, and shows nothing.
            '\u{2060}' => {}
            _ => folded.extend(part.to_lowercase()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::recognise;

    fn index(texts: &[&str]) -> Index {
        let mut index = Index::default();
        for (id, content) in (0..).zip(texts) {
            let words = Words {
                content,
                ..Words::default()
            };
            index.add(CardId(id), &words);
        }
        index
    }

    #[test]
    fn words_are_found_in_any_order_without_case_or_accents() {
        let index = index(&[
            "Une FORÊT de bouleaux",
            "cargo test --locked",
            "192.168.1.10, l’œuvre à 100 %",
        ]);
        for (typed, expected) in [
            ("", vec![0, 1, 2]),
            ("  ", vec![0, 1, 2]),
            ("foret", vec![0]),
            ("boul forêt", vec![0]),
            ("LOCK car", vec![1]),
            ("192.168", vec![2]),
            ("l'oeuvre", vec![2]),
            ("ŒUVRE", vec![2]),
            ("foret cargo", vec![]),
            ("e", vec![0, 1, 2]),
        ] {
            let query = Query::read(typed);
            let found: Vec<i64> = (0..3).filter(|id| index.has(CardId(*id), &query)).collect();
            assert_eq!(found, expected, "{typed}");
        }
        assert!(!index.has(CardId(9), &Query::read("e")), "a card of later");
    }

    #[test]
    fn everything_that_is_known_of_a_card_is_searched() {
        let mut index = Index::default();
        let words = Words {
            content: "un mot",
            name: "Adresse du bureau",
            title: "La Forêt",
            address: "https://example.org/chemin?q=clé",
            source: "Firefox",
            ..Words::default()
        };
        index.add(CardId(1), &words);
        let has = |typed| index.has(CardId(1), &Query::read(typed));
        for typed in [
            "mot",
            "bureau",
            "foret",
            "example.org",
            "cle",
            "firefox mot foret",
        ] {
            assert!(has(typed), "{typed}");
        }
        assert!(!has("motfirefox"), "two of them are not one");
        let line = |word| index.line_with(CardId(1), word);
        assert_eq!(line("foret"), Some("La Forêt"));
        assert_eq!(line("cle"), Some("https://example.org/chemin?q=clé"));
        assert_eq!(line("nothing"), None);
    }

    #[test]
    fn the_marks_are_on_the_letters_of_the_original() {
        for (typed, text, expected) in [
            ("foret", "Une FORÊT, une forêt", vec!["FORÊT", "forêt"]),
            ("oeuvre", "L’œuvre", vec!["œuvre"]),
            // Half of a sign marks all of it.
            ("o", "sœur", vec!["œ"]),
            ("ete", "e\u{301}te\u{301}!", vec!["e\u{301}te\u{301}"]),
            ("fi", "ﬁn", vec!["ﬁ"]),
            ("a b", "abba", vec!["abba"]),
            ("ana", "banana", vec!["ana"]),
            ("test --lo", "cargo test --locked", vec!["test", "--lo"]),
            (
                "--locked",
                "-\u{2060}-\u{2060}locked",
                vec!["-\u{2060}-\u{2060}locked"],
            ),
            ("ss", "Straße", vec!["ß"]),
            ("東", "東京 🦊", vec!["東"]),
            ("x", "abc", vec![]),
            ("/image", "/image", vec![]),
            ("", "abc", vec![]),
        ] {
            let marks = Query::read(typed).marks(text);
            let marked: Vec<&str> = marks.into_iter().map(|mark| &text[mark]).collect();
            assert_eq!(marked, expected, "{typed} in {text}");
        }
    }

    #[test]
    fn a_mark_far_in_a_text_is_in_its_place() {
        let text = format!("{}Ici{}", "é œ ".repeat(3000), " à la fin".repeat(500));
        let marks = Query::read("ICI").marks(&text);
        assert_eq!(marks.len(), 1);
        assert_eq!(&text[marks[0].clone()], "Ici");
    }

    #[test]
    fn a_filter_is_an_exact_word() {
        let mut picture = crate::app::demo::picture(1, None);
        let card = |text: &str| Card {
            face: recognise::text(text),
            ..crate::app::demo::picture(2, None)
        };
        let (link, colour) = (card("https://example.org"), card("#ff7c1e"));
        let keeps = |typed: &str, card: &Card| Query::read(typed).keeps(card);
        for typed in [
            "/image",
            " /IMAGE ",
            "/image chat",
            "chat /image",
            "/link /image",
        ] {
            assert!(keeps(typed, &picture), "{typed}");
            assert!(!keeps(typed, &colour), "{typed}");
        }
        for typed in ["/lien", "/link", "/link /couleur"] {
            assert!(keeps(typed, &link) && !keeps(typed, &picture), "{typed}");
        }
        for typed in ["/couleur", "/colour", "/color"] {
            assert!(keeps(typed, &colour) && !keeps(typed, &link), "{typed}");
        }
        assert!(!keeps("/épinglée", &picture) && !keeps("/image /pinned", &picture));
        picture.pinned = true;
        for typed in ["/épinglée", "/épinglé", "/pinned", "/image /pinned"] {
            assert!(keeps(typed, &picture), "{typed}");
        }

        // These are texts.
        for typed in [
            "/home", "/images", "/image/a", "image", "//image", "a/image",
        ] {
            let query = Query::read(typed);
            assert!(
                !query.is_only_a_filter() && !query.words.is_empty(),
                "{typed}"
            );
            assert!(query.keeps(&colour), "{typed}");
        }
        assert!(Query::read("/image /pinned").is_only_a_filter());
    }

    #[test]
    fn the_names_of_the_filters_are_said_while_one_is_typed() {
        for typed in ["/", "/i", "/imag", "chat /", "/image /c", "/épingl"] {
            assert!(starts_a_filter(typed), "{typed}");
        }
        assert_eq!(Query::read("chat /im"), Query::read("chat"));
        assert_eq!(Query::read("/"), Query::default());
        for typed in [
            "",
            "/image",
            "/image ",
            "/home",
            "a/",
            "/ ",
            "/lien/",
            "/épinglé",
        ] {
            assert!(!starts_a_filter(typed), "{typed}");
        }
    }

    #[test]
    fn an_extract_shows_a_word_that_is_far_in_a_text() {
        let extract =
            |text: &str, typed: &str| index(&[text]).extract(CardId(0), &Query::read(typed));
        assert_eq!(extract("the start of it", "start"), None);
        assert_eq!(extract("one", "/image"), None);
        assert_eq!(
            extract("a\nb\nc\nd\ne\n  the \u{1b}sixth", "sixth").as_deref(),
            Some("…  the sixth")
        );
        assert_eq!(extract("first\nsecond\nthird", "third"), None);
        let long = format!("{}needle and more", "word ".repeat(40));
        let shown = extract(&long, "needle").unwrap();
        assert!(shown.starts_with("…word") && shown.ends_with("needle and more"));
        assert!(shown.len() < 60, "{shown}");
        // One long word is cut where it has to be, between two letters.
        let shown = extract(&format!("{}needle", "é".repeat(400)), "needle").unwrap();
        assert!(shown.starts_with("…é") && shown.ends_with("needle"));
    }
}
