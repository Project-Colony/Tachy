//! The keyboard. Everything goes to the hand: letters to the search, the rest
//! to the cards. Tab goes through the few buttons.

use super::{App, Message};
use crate::ui::focus;
use iced::Task;
use iced::keyboard::key::{Code, Named, Physical};
use iced::keyboard::{Event, Key, Location, Modifiers};

/// The row of digits by the place of its keys: on a French keyboard these write
/// a digit with Shift only.
const DIGITS: [Code; 9] = [
    Code::Digit1,
    Code::Digit2,
    Code::Digit3,
    Code::Digit4,
    Code::Digit5,
    Code::Digit6,
    Code::Digit7,
    Code::Digit8,
    Code::Digit9,
];

/// Page Up and Page Down.
const PAGE: i32 = 5;

/// What a key does while the hand is there.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Deed {
    Step(i32),
    First,
    Last,
    /// Takes the raised card.
    Take {
        paste: bool,
    },
    /// Takes the card with this number, from 0.
    TakeAt {
        place: usize,
        paste: bool,
    },
    Pin,
    Delete,
    Write(String),
    EraseLetter,
    EraseWord,
    /// The next key is written, whatever it is.
    Verbatim,
    Back,
    Focus {
        forward: bool,
    },
    Preferences,
}

fn deed(event: Event, is_searching: bool, verbatim: bool) -> Option<Deed> {
    let Event::KeyPressed {
        key,
        physical_key,
        location,
        modifiers,
        text,
        repeat,
        ..
    } = event
    else {
        return None;
    };
    let text = text
        .filter(|_| !modifiers.control() && !modifiers.logo())
        .map(|text| text.to_string())
        .filter(|text| !text.is_empty() && !text.chars().any(char::is_control));
    if let (true, Some(text)) = (verbatim, &text) {
        return Some(Deed::Write(text.clone()));
    }

    if let Key::Named(named) = &key {
        let named = match named {
            Named::Tab if !modifiers.command() && !modifiers.alt() => Some(Deed::Focus {
                forward: !modifiers.shift(),
            }),
            Named::ArrowLeft => Some(Deed::Step(-1)),
            Named::ArrowRight => Some(Deed::Step(1)),
            Named::PageUp => Some(Deed::Step(-PAGE)),
            Named::PageDown => Some(Deed::Step(PAGE)),
            Named::Home => Some(Deed::First),
            Named::End => Some(Deed::Last),
            Named::Enter if !repeat => Some(Deed::Take {
                paste: modifiers.shift(),
            }),
            Named::Delete if modifiers.shift() && !repeat => Some(Deed::Delete),
            Named::Backspace if modifiers.command() => Some(Deed::EraseWord),
            Named::Backspace => Some(Deed::EraseLetter),
            Named::Escape if !repeat => Some(Deed::Back),
            _ => None,
        };
        // A space is a named key that writes something.
        if named.is_some() || text.is_none() {
            return named;
        }
    }

    // The letter, not its place: these are named after a letter.
    let letter = key.to_latin(physical_key).map(|it| it.to_ascii_lowercase());
    if modifiers.command() && !modifiers.alt() {
        return match letter {
            Some('p') if !repeat => Some(Deed::Pin),
            Some('f') => Some(Deed::Verbatim),
            Some(',') if !repeat => Some(Deed::Preferences),
            _ => None,
        };
    }
    let digit = DIGITS
        .iter()
        .position(|digit| Physical::Code(*digit) == physical_key)
        .filter(|_| location != Location::Numpad && !repeat);
    if let Some(place) = digit {
        let alone = modifiers.is_empty() && !is_searching;
        if alone || (modifiers - Modifiers::SHIFT) == Modifiers::ALT {
            return Some(Deed::TakeAt {
                place,
                paste: modifiers.shift(),
            });
        }
    }
    text.filter(|_| !modifiers.alt()).map(Deed::Write)
}

impl App {
    pub(super) fn key(&mut self, event: Event) -> Task<Message> {
        // While the hand leaves, a key of the window below is not for it.
        if self.is_leaving {
            return Task::none();
        }
        let is_press = matches!(event, Event::KeyPressed { .. });
        if self.page.open {
            return self.page_key(event);
        }
        let Some(deed) = deed(event, !self.deck.query().is_empty(), self.verbatim) else {
            return Task::none();
        };
        if is_press && deed != Deed::Verbatim {
            self.verbatim = false;
        }
        let had_question = self.about_to_delete.is_some() && self.notice.is_some();
        self.clear_notice();

        let done = match deed {
            Deed::Focus { forward } => return focus::step(forward, Message::Focused),
            // There is nothing to search in yet, and no place that shows it.
            Deed::Write(_) | Deed::EraseLetter | Deed::EraseWord | Deed::Verbatim
                if self.shows_steps() =>
            {
                Task::none()
            }
            // The raised card is not the one that is searched for.
            Deed::Pin | Deed::Delete if self.deck.is_waiting() => Task::none(),
            Deed::Step(steps) => self.step_by(steps),
            Deed::First => self.go_to(0),
            Deed::Last => self.go_to(usize::MAX),
            Deed::Take { paste } => self.take_raised(paste),
            Deed::TakeAt { place, paste } => {
                if place < self.count() {
                    self.raise(place);
                    self.take(paste)
                } else {
                    Task::none()
                }
            }
            Deed::Pin => self.pin(),
            Deed::Delete => self.delete(),
            Deed::Write(text) => self.search(format!("{}{text}", self.deck.query())),
            Deed::EraseLetter => {
                let mut query = self.deck.query().to_string();
                query.pop();
                self.search(query)
            }
            Deed::EraseWord => {
                let query = self.deck.query().trim_end();
                let end = query.rfind(char::is_whitespace).map_or(0, |at| at + 1);
                self.search(query[..end].to_string())
            }
            Deed::Verbatim => {
                self.verbatim = true;
                Task::none()
            }
            Deed::Preferences => self.toggle_page(),
            // It answers no to the question.
            Deed::Back if had_question => Task::none(),
            Deed::Back if !self.deck.query().is_empty() => self.search(String::new()),
            Deed::Back => return self.leave(),
        };
        // The keyboard is on the hand again, and not on a button.
        Task::batch([focus::nowhere(), done])
    }

    fn go_to(&mut self, place: usize) -> Task<Message> {
        self.raise(place);
        self.read_details()
    }

    fn page_key(&mut self, event: Event) -> Task<Message> {
        let Event::KeyPressed { key, modifiers, .. } = &event else {
            return Task::none();
        };
        match key {
            Key::Named(Named::Tab) if !modifiers.command() && !modifiers.alt() => {
                focus::step(!modifiers.shift(), Message::Focused)
            }
            Key::Named(Named::Escape) if self.page.lowered.is_some() || self.page.clears => {
                self.page.lowered = None;
                self.page.clears = false;
                Task::none()
            }
            Key::Named(Named::Escape) => self.toggle_page(),
            _ if deed(event.clone(), false, false) == Some(Deed::Preferences) => self.toggle_page(),
            _ => Task::none(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: Key, code: Code, modifiers: Modifiers, text: Option<&str>) -> Event {
        Event::KeyPressed {
            modified_key: key.clone(),
            key,
            physical_key: Physical::Code(code),
            location: Location::Standard,
            modifiers,
            text: text.map(Into::into),
            repeat: false,
        }
    }

    fn letter(letter: &str) -> Key {
        Key::Character(letter.into())
    }

    /// The first key of the top row, on both keyboards.
    fn first_digit(is_french: bool, modifiers: Modifiers) -> Event {
        let (plain, shifted) = if is_french { ("&", "1") } else { ("1", "!") };
        let text = if modifiers.shift() { shifted } else { plain };
        press(letter(plain), Code::Digit1, modifiers, Some(text))
    }

    #[test]
    fn the_top_row_takes_a_card_on_every_keyboard() {
        let first = Some(Deed::TakeAt {
            place: 0,
            paste: false,
        });
        for is_french in [true, false] {
            let key = |modifiers| first_digit(is_french, modifiers);
            assert_eq!(deed(key(Modifiers::empty()), false, false), first);
            assert_eq!(deed(key(Modifiers::ALT), false, false), first);
            assert_eq!(deed(key(Modifiers::ALT), true, false), first);
            assert_eq!(
                deed(key(Modifiers::ALT | Modifiers::SHIFT), true, false),
                Some(Deed::TakeAt {
                    place: 0,
                    paste: true
                })
            );
            // While searching, and with Shift, it writes what it writes.
            let written = |modifiers, searching| match deed(key(modifiers), searching, false) {
                Some(Deed::Write(text)) => text,
                other => panic!("{other:?}"),
            };
            let (plain, shifted) = if is_french { ("&", "1") } else { ("1", "!") };
            assert_eq!(written(Modifiers::empty(), true), plain);
            assert_eq!(written(Modifiers::SHIFT, false), shifted);
            // After Ctrl+F too.
            assert_eq!(
                deed(key(Modifiers::empty()), false, true),
                Some(Deed::Write(plain.into()))
            );
        }
    }

    #[test]
    fn the_number_pad_and_the_other_digits_write() {
        let mut pad = press(letter("1"), Code::Numpad1, Modifiers::empty(), Some("1"));
        if let Event::KeyPressed { location, .. } = &mut pad {
            *location = Location::Numpad;
        }
        assert_eq!(deed(pad, false, false), Some(Deed::Write("1".into())));
        let zero = press(letter("à"), Code::Digit0, Modifiers::empty(), Some("à"));
        assert_eq!(deed(zero, false, false), Some(Deed::Write("à".into())));
    }

    #[test]
    fn a_shortcut_of_the_desktop_writes_nothing() {
        // The hand opens while these keys are still down.
        let keys = Modifiers::LOGO | Modifiers::SHIFT;
        let opening = press(letter("v"), Code::KeyV, keys, Some("V"));
        assert_eq!(deed(opening, false, false), None);
        let control = press(letter("c"), Code::KeyC, Modifiers::CTRL, Some("\u{3}"));
        assert_eq!(deed(control, false, false), None);
        // AltGr writes, and is none of these.
        let at = press(letter("à"), Code::Digit0, Modifiers::empty(), Some("@"));
        assert_eq!(deed(at, false, false), Some(Deed::Write("@".into())));
    }

    #[test]
    fn named_keys_do_what_the_preferences_say() {
        let named = |key, code, modifiers| {
            let text = matches!(key, Named::Space).then_some(" ");
            deed(press(Key::Named(key), code, modifiers, text), false, false)
        };
        let none = Modifiers::empty();
        assert_eq!(
            named(Named::Space, Code::Space, none),
            Some(Deed::Write(" ".into()))
        );
        assert_eq!(
            named(Named::Enter, Code::Enter, Modifiers::SHIFT),
            Some(Deed::Take { paste: true })
        );
        assert_eq!(named(Named::Delete, Code::Delete, none), None);
        assert_eq!(
            named(Named::Delete, Code::Delete, Modifiers::SHIFT),
            Some(Deed::Delete)
        );
        let pin = press(letter("p"), Code::KeyP, Modifiers::COMMAND, None);
        assert_eq!(deed(pin, true, false), Some(Deed::Pin));
    }
}
