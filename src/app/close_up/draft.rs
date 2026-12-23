//! A text that the user changes. The editor of iced has no way back, so each step
//! is kept here.

use iced::time::Instant;
use iced::widget::text_editor::{Action, Content, Cursor, Edit, Line, LineEnding, Position};
use std::sync::Arc;

/// The steps that are kept, in number and in bytes.
const MOST_STEPS: usize = 1000;
const MOST_BYTES: usize = 16_000_000;

/// One change: at this place, one text took the place of another.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Step {
    at: usize,
    removed: String,
    added: String,
}

impl Step {
    /// `caret` is where the caret is in `after`: at the end of what was added, or
    /// "f" before "fin" would look as if it came after the first letter.
    fn between(before: &str, after: &str, caret: usize) -> Option<Self> {
        if before == after {
            return None;
        }
        let rest = &after[caret..];
        let (old, new) = match before.strip_suffix(rest) {
            Some(old) => (old, &after[..caret]),
            None => (before, after),
        };
        let same = old.bytes().zip(new.bytes());
        let at = same.take_while(|(old, new)| old == new).count();
        // Between two letters, in both.
        let at = old.floor_char_boundary(at).min(new.floor_char_boundary(at));
        Some(Self {
            at,
            removed: old[at..].to_string(),
            added: new[at..].to_string(),
        })
    }

    fn bytes(&self) -> usize {
        self.removed.len() + self.added.len()
    }

    /// Goes on with a step in the same word. `false` when it is another step.
    fn joins(&mut self, next: &Self) -> bool {
        let is_letter = |text: &str| text.chars().count() == 1 && text != "\n";
        if self.removed.is_empty()
            && next.removed.is_empty()
            && is_letter(&next.added)
            && next.at == self.at + self.added.len()
            && !(self.added.ends_with(char::is_whitespace)
                && !next.added.starts_with(char::is_whitespace))
        {
            self.added.push_str(&next.added);
            return true;
        }
        if self.added.is_empty()
            && next.added.is_empty()
            && is_letter(&next.removed)
            && next.at + next.removed.len() == self.at
            && !(self.removed.starts_with(char::is_whitespace)
                && !next.removed.starts_with(char::is_whitespace))
        {
            self.at = next.at;
            self.removed.insert_str(0, &next.removed);
            return true;
        }
        false
    }
}

#[derive(Debug)]
pub struct Draft {
    content: Content,
    /// What `content` holds.
    text: String,
    original: Arc<str>,
    done: Vec<Step>,
    undone: Vec<Step>,
    /// The next letter starts a step of its own.
    is_apart: bool,
    /// When the user was asked whether the changes go. The next change takes the
    /// question back.
    pub asked: Option<Instant>,
    /// A card of it was asked for.
    pub is_sent: bool,
}

impl Draft {
    pub fn new(original: Arc<str>) -> Self {
        let content = Content::with_text(&original);
        Self {
            text: content.text(),
            content,
            original,
            done: Vec::new(),
            undone: Vec::new(),
            is_apart: true,
            asked: None,
            is_sent: false,
        }
    }

    pub fn content(&self) -> &Content {
        &self.content
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn is_changed(&self) -> bool {
        // The editor can end the lines in its own way.
        !self.done.is_empty() && self.text != *self.original
    }

    /// This much of it has a card now. What was written since has none.
    pub fn keeps(&mut self, text: &str) {
        self.original = text.into();
    }

    pub fn can_undo(&self) -> bool {
        !self.done.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.undone.is_empty()
    }

    pub fn selection(&self) -> Option<String> {
        self.content.selection().filter(|part| !part.is_empty())
    }

    pub fn perform(&mut self, action: Action) {
        let is_edit = action.is_edit();
        // Several letters at once, or the end of a line, are a step of their own.
        let is_large = matches!(action, Action::Edit(Edit::Paste(_) | Edit::Enter));
        let is_scroll = matches!(action, Action::Scroll { .. });
        self.content.perform(action);
        if !is_scroll {
            self.asked = None;
        }
        if !is_edit {
            self.is_apart |= !is_scroll;
            return;
        }
        let text = self.content.text();
        let caret = place_of(&self.content, self.content.cursor().position);
        let Some(step) = Step::between(&self.text, &text, caret) else {
            return;
        };
        self.text = text;
        self.undone.clear();
        let is_apart = std::mem::replace(&mut self.is_apart, is_large) || is_large;
        let is_joined = !is_apart && self.done.last_mut().is_some_and(|last| last.joins(&step));
        if !is_joined {
            self.done.push(step);
            self.forget_the_oldest();
        }
    }

    pub fn delete_selection(&mut self) {
        self.is_apart = true;
        self.perform(Action::Edit(Edit::Delete));
        self.is_apart = true;
    }

    fn forget_the_oldest(&mut self) {
        let mut bytes: usize = self.done.iter().map(Step::bytes).sum();
        let mut first = 0;
        while self.done.len() - first > 1
            && (self.done.len() - first > MOST_STEPS || bytes > MOST_BYTES)
        {
            bytes -= self.done[first].bytes();
            first += 1;
        }
        self.done.drain(..first);
    }

    pub fn undo(&mut self) {
        if let Some(step) = self.done.pop() {
            self.replace(step.at, step.added.len(), &step.removed);
            self.undone.push(step);
        }
    }

    pub fn redo(&mut self) {
        if let Some(step) = self.undone.pop() {
            self.replace(step.at, step.removed.len(), &step.added);
            self.done.push(step);
        }
    }

    /// Puts `new` in the place of `length` bytes at `at`, through the editor, which
    /// stays where it is in the text.
    fn replace(&mut self, at: usize, length: usize, new: &str) {
        self.asked = None;
        self.is_apart = true;
        let (start, end) = (
            position(&self.content, at),
            position(&self.content, at + length),
        );
        let mut expected = String::with_capacity(self.text.len() - length + new.len());
        expected.push_str(&self.text[..at]);
        expected.push_str(new);
        expected.push_str(&self.text[at + length..]);

        self.content.move_to(Cursor {
            position: end,
            selection: (length > 0).then_some(start),
        });
        if length > 0 {
            self.content.perform(Action::Edit(Edit::Delete));
        }
        if !new.is_empty() {
            self.content
                .perform(Action::Edit(Edit::Paste(Arc::new(new.to_string()))));
        }
        self.text = self.content.text();
        if self.text != expected {
            // It ends its lines in another way than it did here.
            self.content = Content::with_text(&expected);
            self.text = expected;
            let position = position(&self.content, at + new.len());
            self.content.move_to(Cursor {
                position,
                selection: None,
            });
        }
    }
}

/// The bytes of a line in the text. Only the editor knows where its lines end: at
/// a lone "\r" too, and not everywhere when a text was pasted.
fn length(line: &Line<'_>) -> usize {
    let end = match line.ending {
        // As the editor writes it between two lines.
        LineEnding::None => LineEnding::default(),
        end => end,
    };
    line.text.len() + end.as_str().len()
}

fn position(content: &Content, at: usize) -> Position {
    let mut start = 0;
    let mut place = Position { line: 0, column: 0 };
    for (number, line) in content.lines().enumerate() {
        place = Position {
            line: number,
            // Not between the two signs that end a line.
            column: (at - start).min(line.text.len()),
        };
        let next = start + length(&line);
        if at < next {
            break;
        }
        start = next;
    }
    place
}

fn place_of(content: &Content, position: Position) -> usize {
    let before = content.lines().take(position.line);
    before.map(|line| length(&line)).sum::<usize>() + position.column
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::demo::with_globals;
    use iced::widget::text_editor::Motion;

    fn draft(text: &str) -> Draft {
        Draft::new(text.into())
    }

    fn write(draft: &mut Draft, text: &str) {
        for letter in text.chars() {
            draft.perform(Action::Edit(match letter {
                '\n' => Edit::Enter,
                letter => Edit::Insert(letter),
            }));
        }
    }

    #[test]
    fn a_word_is_one_step_back() {
        with_globals(|| {
            let mut draft = draft("fin");
            assert!(!draft.is_changed() && !draft.can_undo());
            write(&mut draft, "une forêt ");
            assert_eq!(draft.text(), "une forêt fin");
            draft.undo();
            assert_eq!(draft.text(), "une fin");
            draft.undo();
            assert_eq!(draft.text(), "fin");
            assert!(!draft.can_undo() && !draft.is_changed());
            draft.undo();
            draft.redo();
            assert_eq!(draft.text(), "une fin");
            write(&mut draft, "x");
            assert!(!draft.can_redo(), "it went another way");
            assert_eq!(draft.text(), "une xfin");

            // The first letters are those that follow.
            let mut draft = self::draft("fin");
            write(&mut draft, "fifi");
            assert_eq!(draft.done.len(), 1);
            draft.undo();
            assert_eq!(draft.text(), "fin");
        });
    }

    #[test]
    fn erasing_and_moving_start_other_steps() {
        with_globals(|| {
            let mut draft = draft("");
            write(&mut draft, "abc");
            for _ in 0..2 {
                draft.perform(Action::Edit(Edit::Backspace));
            }
            assert_eq!(draft.text(), "a");
            draft.undo();
            assert_eq!(draft.text(), "abc");
            draft.perform(Action::Move(Motion::Home));
            write(&mut draft, "x");
            write(&mut draft, "y");
            draft.undo();
            assert_eq!(draft.text(), "abc");

            draft.perform(Action::SelectAll);
            assert_eq!(draft.selection().as_deref(), Some("abc"));
            draft.delete_selection();
            assert_eq!((draft.text(), draft.selection()), ("", None));
            draft.undo();
            assert_eq!(draft.text(), "abc");
        });
    }

    #[test]
    fn every_step_can_be_taken_back_and_done_again() {
        with_globals(|| {
            // The same numbers at each run.
            let mut seed = 7u32;
            let mut any = |below: u32| {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                (seed >> 16) % below
            };
            for original in [
                "",
                "é🦊\nligne\n",
                "a\r\nb\r\n\r\nfin",
                "e\u{301}\n\n",
                "10 %\r50 %\rété\r",
                "ab\n\rcd\n\r\n\r",
                "a\r\rb\r\n\rc\n\n\r\r\n",
            ] {
                let mut draft = draft(original);
                let start = draft.text().to_string();
                assert_eq!(start, original);
                for _ in 0..400 {
                    let action = match any(14) {
                        0 => Action::Edit(Edit::Enter),
                        1 | 2 => Action::Edit(Edit::Backspace),
                        3 => Action::Edit(Edit::Delete),
                        4 => Action::Edit(Edit::Paste(Arc::new("deux\nlignes 🦊".into()))),
                        5 => Action::Move(Motion::Left),
                        6 => Action::Move(Motion::Up),
                        7 => Action::Select(Motion::WordRight),
                        8 => Action::Select(Motion::Down),
                        9 => Action::Move(Motion::DocumentEnd),
                        10 => {
                            let ends = ["\r", "é\r\n", "\n\rx", "a\rb\n\r\r"];
                            Action::Edit(Edit::Paste(Arc::new(ends[any(4) as usize].into())))
                        }
                        _ => Action::Edit(Edit::Insert(['a', 'é', ' ', '🦊'][any(4) as usize])),
                    };
                    draft.perform(action);
                    assert_eq!(draft.text(), draft.content.text());
                }
                let end = draft.text().to_string();
                while draft.can_undo() {
                    draft.undo();
                    assert_eq!(draft.text(), draft.content.text());
                }
                assert_eq!(draft.text(), start, "{original:?}");
                while draft.can_redo() {
                    draft.redo();
                }
                assert_eq!(draft.text(), end, "{original:?}");
            }
        });
    }

    #[test]
    fn a_step_back_after_a_lone_carriage_return() {
        with_globals(|| {
            for text in ["a\rb", "ab\n\rcd", "é\rété\r", "a\r\nb"] {
                let mut draft = draft(text);
                draft.perform(Action::Move(Motion::DocumentEnd));
                write(&mut draft, "e");
                assert_eq!(draft.text(), format!("{text}e"));
                draft.undo();
                assert_eq!(draft.text(), text);
                draft.redo();
                assert_eq!(draft.text(), format!("{text}e"));
            }
        });
    }

    #[test]
    fn the_steps_do_not_fill_the_memory() {
        with_globals(|| {
            let mut draft = draft("");
            let large = Arc::new("x".repeat(3_000_000));
            for _ in 0..8 {
                draft.perform(Action::SelectAll);
                draft.perform(Action::Edit(Edit::Paste(large.clone())));
                draft.perform(Action::Edit(Edit::Insert('y')));
            }
            let kept: usize = draft.done.iter().map(Step::bytes).sum();
            assert!(kept <= MOST_BYTES + 6_000_001, "{kept}");
        });
    }
}
