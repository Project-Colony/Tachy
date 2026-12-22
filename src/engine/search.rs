//! The search: every word must be there, in any order and inside other words.
//! Capitals and accents do not count, so "foret" finds "Forêt".

use super::card::CardId;
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// The words of every card, kept in memory while the hand is open.
#[derive(Debug, Clone, Default)]
pub struct Index(Vec<(CardId, String)>);

impl Index {
    pub(super) fn add(&mut self, card: CardId, words: &str) {
        self.0.push((card, folded(words)));
    }

    /// The cards that hold every word of `query`, in the order of the history.
    /// An empty search finds everything.
    pub fn find(&self, query: &str) -> Vec<CardId> {
        let query = folded(query);
        let words: Vec<_> = query.split_whitespace().collect();
        self.0
            .iter()
            .filter(|(_, text)| words.iter().all(|word| text.contains(word)))
            .map(|(card, _)| *card)
            .collect()
    }
}

fn folded(text: &str) -> String {
    let mut folded = String::with_capacity(text.len());
    for letter in text.nfkd().filter(|letter| !is_combining_mark(*letter)) {
        match letter {
            'œ' | 'Œ' => folded.push_str("oe"),
            'æ' | 'Æ' => folded.push_str("ae"),
            'ß' | 'ẞ' => folded.push_str("ss"),
            // What a keyboard types where a text has the printed sign.
            '’' => folded.push('\''),
            _ => folded.extend(letter.to_lowercase()),
        }
    }
    folded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_are_found_in_any_order_without_case_or_accents() {
        let mut index = Index::default();
        for (id, text) in [
            (3, "Une FORÊT de bouleaux"),
            (2, "cargo test --locked"),
            (1, "192.168.1.10, l’œuvre à 100 %"),
        ] {
            index.add(CardId(id), text);
        }
        let find = |query| {
            let found = index.find(query);
            found.into_iter().map(|card| card.0).collect::<Vec<_>>()
        };

        assert_eq!(find(""), [3, 2, 1]);
        assert_eq!(find("  "), [3, 2, 1]);
        assert_eq!(find("foret"), [3]);
        assert_eq!(find("boul forêt"), [3]);
        assert_eq!(find("LOCK car"), [2]);
        assert_eq!(find("192.168"), [1]);
        assert_eq!(find("l'oeuvre"), [1]);
        assert_eq!(find("foret cargo"), Vec::<i64>::new());
        assert_eq!(find("e"), [3, 2, 1]);
    }

    #[test]
    fn letters_written_in_two_parts_are_the_same() {
        assert_eq!(folded("e\u{301}te\u{301}"), folded("ÉTÉ"));
        assert_eq!(folded("ﬁn"), "fin");
    }
}
