//! The keyboard. Everything goes to the hand: letters to the search, the rest
//! to the cards. Tab goes through the few buttons.

use super::programs::Errand;
use super::{App, How, Message, Tone};
use crate::engine::control::Request;
use crate::i18n::t;
use crate::ui::focus;
use crate::ui::zoom::Move;
use iced::keyboard::key::{Code, Named, Physical};
use iced::keyboard::{Event, Key, Location, Modifiers};
use iced::time::Duration;
use iced::{Task, Vector};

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
const MINUS_PAGE: i32 = -PAGE;

/// What a key does while the hand is there.
#[derive(Debug, Clone, PartialEq)]
enum Deed {
    Step(i32),
    First,
    Last,
    /// Lifts cards on the way to this many places.
    LiftTo(i32),
    /// Lifts the raised card, or puts it back.
    Lift,
    /// Another way to join the lifted texts.
    Joint,
    /// Takes the raised card.
    Take {
        shift: bool,
        plain: bool,
    },
    /// Takes the card with this number, from 0.
    TakeAt {
        place: usize,
        shift: bool,
    },
    Pin,
    /// Moves a pinned card by this many places.
    MovePin(i32),
    Name,
    Delete,
    /// Brings the last deleted card back.
    Undo,
    /// The line that erases the last minutes.
    Forget,
    /// Brings the raised card closer.
    Closer,
    /// Puts it back.
    Back,
    Edit,
    Save,
    /// The link, or the page of origin.
    Open,
    /// The text of a picture becomes a card.
    ReadText,
    Errand(Errand),
    /// The next card of the pile.
    TakeNext,
    Picture(Move),
    Write(String),
    EraseLetter,
    EraseWord,
    /// The next key is written, whatever it is.
    Verbatim,
    Escape,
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
            Named::ArrowLeft | Named::ArrowRight | Named::ArrowUp | Named::ArrowDown
                if modifiers == Modifiers::COMMAND =>
            {
                Some(Deed::Picture(Move::Drag(shift(*named))))
            }
            Named::ArrowLeft if modifiers == Modifiers::COMMAND | Modifiers::SHIFT => {
                Some(Deed::MovePin(-1))
            }
            Named::ArrowRight if modifiers == Modifiers::COMMAND | Modifiers::SHIFT => {
                Some(Deed::MovePin(1))
            }
            Named::ArrowLeft if modifiers == Modifiers::SHIFT => Some(Deed::LiftTo(-1)),
            Named::ArrowRight if modifiers == Modifiers::SHIFT => Some(Deed::LiftTo(1)),
            Named::Space if modifiers == Modifiers::COMMAND && !repeat => Some(Deed::Lift),
            Named::F2 if modifiers.is_empty() && !repeat => Some(Deed::Name),
            Named::ArrowLeft => Some(Deed::Step(-1)),
            Named::ArrowRight => Some(Deed::Step(1)),
            Named::ArrowUp if modifiers.is_empty() => Some(Deed::Closer),
            Named::ArrowDown if modifiers.is_empty() => Some(Deed::Back),
            Named::PageUp => Some(Deed::Step(-PAGE)),
            Named::PageDown => Some(Deed::Step(PAGE)),
            Named::Home => Some(Deed::First),
            Named::End => Some(Deed::Last),
            Named::Enter if !repeat => Some(Deed::Take {
                shift: modifiers.shift(),
                plain: modifiers.command(),
            }),
            Named::Delete if modifiers.shift() && !repeat => Some(Deed::Delete),
            Named::Backspace if modifiers.command() => Some(Deed::EraseWord),
            Named::Backspace => Some(Deed::EraseLetter),
            Named::Escape if !repeat => Some(Deed::Escape),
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
            Some('z') if !repeat && !modifiers.shift() => Some(Deed::Undo),
            Some('h') if !repeat => Some(Deed::Forget),
            Some('j') if !repeat => Some(Deed::Joint),
            Some('f') => Some(Deed::Verbatim),
            Some('e') if !repeat => Some(Deed::Edit),
            Some('s') if !repeat => Some(Deed::Save),
            Some('o') if !repeat => Some(Deed::Open),
            Some('t') if !repeat => Some(Deed::ReadText),
            Some('a') if !repeat => Some(Deed::Errand(Errand::Annotate)),
            Some('d') if !repeat => Some(Deed::Errand(Errand::Send)),
            Some('r') if !repeat => Some(Deed::Errand(Errand::Show)),
            Some('n') if !repeat => Some(Deed::TakeNext),
            Some(',') if !repeat => Some(Deed::Preferences),
            _ => zoom_of(&key, physical_key).map(Deed::Picture),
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
                shift: modifiers.shift(),
            });
        }
    }
    text.filter(|_| !modifiers.alt()).map(Deed::Write)
}

fn without_last_word(typed: &str) -> String {
    let typed = typed.trim_end();
    let end = typed.rfind(char::is_whitespace).map_or(0, |at| at + 1);
    typed[..end].to_string()
}

/// How far Ctrl and an arrow move a picture.
const SHIFT: f32 = 80.0;

fn shift(arrow: Named) -> Vector {
    match arrow {
        Named::ArrowLeft => Vector::new(SHIFT, 0.0),
        Named::ArrowRight => Vector::new(-SHIFT, 0.0),
        Named::ArrowUp => Vector::new(0.0, SHIFT),
        _ => Vector::new(0.0, -SHIFT),
    }
}

/// Ctrl with "+", "-" or "0". On a French keyboard these are written with Shift,
/// or not at all, so the place of the key counts too.
fn zoom_of(key: &Key, place: Physical) -> Option<Move> {
    let is_key = |code| place == Physical::Code(code);
    let writes = |sign: &str| matches!(key, Key::Character(text) if text.as_str() == sign);
    // Around the middle, which only the picture knows.
    let closer = |times| Move::Closer { times, at: None };
    if writes("+") || writes("=") || is_key(Code::NumpadAdd) {
        Some(closer(1.25))
    } else if writes("-") || is_key(Code::NumpadSubtract) {
        Some(closer(0.8))
    } else if is_key(Code::Digit0) || is_key(Code::Numpad0) {
        Some(Move::Toggle(None))
    } else {
        None
    }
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
        if self.is_editing() {
            return self.edit_key(event);
        }
        if self.naming.is_some() {
            return self.name_key(event);
        }
        if self.forgetting.is_some() {
            return self.forget_key(event);
        }
        let Some(deed) = deed(event, !self.deck.typed().is_empty(), self.verbatim) else {
            return Task::none();
        };
        if is_press && deed != Deed::Verbatim {
            self.verbatim = false;
        }
        if let Deed::Write(letters) = &deed
            && self.write_apart(letters.clone())
        {
            return Task::none();
        }
        // Enter would take the card, and the letters would be lost.
        if matches!(deed, Deed::Take { .. }) && self.is_about_to_edit() {
            return Task::none();
        }
        let had_question = !self.about_to_delete.is_empty() && self.notice.is_some();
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
            Deed::Pin
            | Deed::MovePin(_)
            | Deed::Name
            | Deed::Lift
            | Deed::LiftTo(_)
            | Deed::Delete
            | Deed::Edit
            | Deed::Save
            | Deed::Open
            | Deed::ReadText
            | Deed::Errand(_)
                if self.deck.is_waiting() =>
            {
                Task::none()
            }
            // In a tall picture these go through it, as they do in a long text.
            Deed::Step(steps @ (PAGE | MINUS_PAGE)) if self.picture_goes_on() => {
                self.zoom(Move::Page(0.9 * steps.signum() as f32))
            }
            Deed::First if self.picture_goes_on() => self.zoom(Move::Top),
            Deed::Last if self.picture_goes_on() => self.zoom(Move::Bottom),
            Deed::Step(steps) => self.step_by(steps),
            // The last copy: the pinned cards are on its left.
            Deed::First => self.go_to(self.deck.pins()),
            Deed::Last => self.go_to(usize::MAX),
            Deed::LiftTo(steps) => self.lift_by(steps),
            Deed::Lift => self.lift_raised(),
            Deed::Joint => {
                self.change_joint();
                Task::none()
            }
            Deed::Take { shift, plain } => self.take_raised(How {
                paste: self.pastes_with(shift),
                plain,
            }),
            // Nobody sees the numbers then.
            Deed::TakeAt { .. } if !self.lifted().is_empty() => {
                self.say(Tone::Quiet, t("lift_digit").to_string());
                Task::none()
            }
            Deed::TakeAt { place, shift } => {
                // The pinned cards have no number.
                let place = self.deck.pins() + place;
                if place < self.count() {
                    self.raise(place);
                    self.take(How {
                        paste: self.pastes_with(shift),
                        plain: false,
                    })
                } else {
                    Task::none()
                }
            }
            Deed::Pin => self.pin(self.targets()),
            Deed::MovePin(steps) => self.move_pin(steps),
            Deed::Name => {
                self.start_naming();
                Task::none()
            }
            Deed::Delete => self.delete(self.targets()),
            Deed::Undo => self.ask(Request::Undo),
            Deed::Forget => self.toggle_forgetting(),
            Deed::Closer => self.look_closer(),
            Deed::Back => {
                self.lower();
                Task::none()
            }
            Deed::Edit => return self.edit_text(),
            Deed::Save => self.save_card(),
            Deed::Open => self.open_page(),
            Deed::ReadText => self.read_text(),
            Deed::Errand(errand) => self.run_errand(errand),
            Deed::TakeNext => self.take_next(),
            Deed::Picture(change) => self.zoom(change),
            Deed::Write(text) => self.search(format!("{}{text}", self.deck.typed())),
            Deed::EraseLetter => {
                let mut query = self.deck.typed().to_string();
                query.pop();
                self.search(query)
            }
            Deed::EraseWord => self.search(without_last_word(self.deck.typed())),
            Deed::Verbatim => {
                self.verbatim = true;
                Task::none()
            }
            Deed::Preferences => self.toggle_page(),
            // It answers no to the question.
            Deed::Escape if had_question => Task::none(),
            Deed::Escape if self.stop_reading() => Task::none(),
            Deed::Escape if self.close_up.is_some() => {
                self.lower();
                Task::none()
            }
            Deed::Escape if !self.deck.typed().is_empty() => self.search(String::new()),
            Deed::Escape if !self.lifted().is_empty() => {
                self.lifted.clear();
                Task::none()
            }
            Deed::Escape => return self.leave(),
        };
        // The keyboard is on the hand again, and not on a button.
        Task::batch([focus::nowhere(), done])
    }

    pub(super) fn go_to(&mut self, place: usize) -> Task<Message> {
        self.raise(place);
        Task::batch([self.read_details(), self.follow()])
    }

    fn picture_goes_on(&mut self) -> bool {
        self.picture().is_some_and(|zoom| zoom.goes_on())
    }

    /// The editor has the keys that write. These are what it leaves.
    fn edit_key(&mut self, event: Event) -> Task<Message> {
        let Event::KeyPressed {
            key,
            modifiers,
            repeat,
            ..
        } = &event
        else {
            return Task::none();
        };
        match key {
            Key::Named(Named::Tab) if !modifiers.command() && !modifiers.alt() => {
                return focus::step(!modifiers.shift(), Message::Focused);
            }
            // A key that is held down answers nothing.
            Key::Named(Named::Escape) if *repeat => {}
            Key::Named(Named::Escape) => return self.leave_draft(Duration::ZERO),
            Key::Named(Named::Enter) if modifiers.command() => return self.keep_draft(),
            // Every letter and digit writes here.
            _ => match deed(event, true, true) {
                Some(Deed::Save) => return self.keep_draft(),
                Some(Deed::Write(letters)) => {
                    self.write_apart(letters);
                }
                _ => {}
            },
        }
        Task::none()
    }

    /// Everything that writes goes to the name of the card.
    fn name_key(&mut self, event: Event) -> Task<Message> {
        match deed(event, true, true) {
            Some(Deed::Write(letters)) => self.write_name(|name| format!("{name}{letters}")),
            Some(Deed::EraseLetter) => self.write_name(|name| {
                let mut name = name.to_string();
                name.pop();
                name
            }),
            Some(Deed::EraseWord) => self.write_name(without_last_word),
            Some(Deed::Take { .. }) => return self.keep_name(),
            Some(Deed::Escape) => self.naming = None,
            _ => {}
        }
        Task::none()
    }

    fn forget_key(&mut self, event: Event) -> Task<Message> {
        match deed(event, false, false) {
            Some(Deed::Focus { forward }) => return focus::step(forward, Message::Focused),
            Some(Deed::Step(steps)) => self.step_forgetting(steps),
            Some(Deed::Take { .. }) => return self.forget(),
            Some(Deed::Escape | Deed::Forget) => self.forgetting = None,
            _ => {}
        }
        Task::none()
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
            _ => match deed(event, false, false) {
                Some(Deed::Preferences) => self.toggle_page(),
                Some(Deed::Forget) => self.toggle_forgetting(),
                _ => Task::none(),
            },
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
            shift: false,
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
                    shift: true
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

    /// Every line of the map of the keys, on a French and on an American keyboard.
    #[test]
    fn each_key_of_the_map_does_its_deed() {
        const NONE: Modifiers = Modifiers::empty();
        const CTRL: Modifiers = Modifiers::COMMAND;
        let named = |key, code, modifiers| press(Key::Named(key), code, modifiers, None);
        let take = |shift, plain| Deed::Take { shift, plain };
        for (key, code, modifiers, expected) in [
            (Named::ArrowLeft, Code::ArrowLeft, NONE, Deed::Step(-1)),
            (Named::ArrowRight, Code::ArrowRight, NONE, Deed::Step(1)),
            (Named::PageUp, Code::PageUp, NONE, Deed::Step(-5)),
            (Named::PageDown, Code::PageDown, NONE, Deed::Step(5)),
            (Named::Home, Code::Home, NONE, Deed::First),
            (Named::End, Code::End, NONE, Deed::Last),
            (Named::ArrowUp, Code::ArrowUp, NONE, Deed::Closer),
            (Named::ArrowDown, Code::ArrowDown, NONE, Deed::Back),
            (Named::Escape, Code::Escape, NONE, Deed::Escape),
            (Named::Enter, Code::Enter, NONE, take(false, false)),
            (
                Named::Enter,
                Code::Enter,
                Modifiers::SHIFT,
                take(true, false),
            ),
            (Named::Enter, Code::Enter, CTRL, take(false, true)),
            (
                Named::Enter,
                Code::Enter,
                CTRL | Modifiers::SHIFT,
                take(true, true),
            ),
            (Named::Delete, Code::Delete, Modifiers::SHIFT, Deed::Delete),
            (Named::Backspace, Code::Backspace, NONE, Deed::EraseLetter),
            (Named::Backspace, Code::Backspace, CTRL, Deed::EraseWord),
            (Named::Tab, Code::Tab, NONE, Deed::Focus { forward: true }),
            (Named::F2, Code::F2, NONE, Deed::Name),
            (Named::Space, Code::Space, CTRL, Deed::Lift),
            (
                Named::ArrowLeft,
                Code::ArrowLeft,
                Modifiers::SHIFT,
                Deed::LiftTo(-1),
            ),
            (
                Named::ArrowRight,
                Code::ArrowRight,
                Modifiers::SHIFT,
                Deed::LiftTo(1),
            ),
            (
                Named::ArrowLeft,
                Code::ArrowLeft,
                CTRL | Modifiers::SHIFT,
                Deed::MovePin(-1),
            ),
            (
                Named::ArrowRight,
                Code::ArrowRight,
                CTRL | Modifiers::SHIFT,
                Deed::MovePin(1),
            ),
        ] {
            for searching in [false, true] {
                let done = deed(named(key, code, modifiers), searching, false);
                assert_eq!(done.as_ref(), Some(&expected), "{key:?}");
            }
        }
        assert_eq!(
            deed(named(Named::Delete, Code::Delete, NONE), false, false),
            None
        );
        let space = press(Key::Named(Named::Space), Code::Space, NONE, Some(" "));
        assert_eq!(deed(space, false, false), Some(Deed::Write(" ".into())));

        // The letters count, and not their places: some are elsewhere for
        // whoever has another keyboard.
        for (name, code, expected) in [
            ("p", Code::KeyP, Deed::Pin),
            ("f", Code::KeyF, Deed::Verbatim),
            ("e", Code::KeyE, Deed::Edit),
            ("s", Code::KeyS, Deed::Save),
            ("o", Code::KeyO, Deed::Open),
            // Where an American keyboard has W.
            ("z", Code::KeyW, Deed::Undo),
            ("h", Code::KeyH, Deed::Forget),
            ("j", Code::KeyJ, Deed::Joint),
            ("t", Code::KeyT, Deed::ReadText),
            // Where an American keyboard has Q.
            ("a", Code::KeyQ, Deed::Errand(Errand::Annotate)),
            ("d", Code::KeyD, Deed::Errand(Errand::Send)),
            ("r", Code::KeyR, Deed::Errand(Errand::Show)),
            ("n", Code::KeyN, Deed::TakeNext),
            (",", Code::KeyM, Deed::Preferences),
            (",", Code::Comma, Deed::Preferences),
        ] {
            let key = press(letter(name), code, CTRL, None);
            assert_eq!(deed(key, true, false).as_ref(), Some(&expected), "{name}");
        }

        // Ctrl and "+", "-" or "0", as each keyboard writes them.
        let zoom = |key: Key, code| match deed(press(key, code, CTRL, None), false, false) {
            Some(Deed::Picture(Move::Closer { times, at: None })) => times,
            Some(Deed::Picture(Move::Toggle(None))) => 0.0,
            other => panic!("{other:?}"),
        };
        for (sign, code) in [
            ("=", Code::Equal),
            ("+", Code::Equal),
            ("+", Code::NumpadAdd),
        ] {
            assert!(zoom(letter(sign), code) > 1.0);
        }
        for (sign, code) in [
            ("-", Code::Digit6),
            ("-", Code::Minus),
            ("-", Code::NumpadSubtract),
        ] {
            let times = zoom(letter(sign), code);
            assert!(times > 0.0 && times < 1.0);
        }
        for (sign, code) in [
            ("0", Code::Digit0),
            ("à", Code::Digit0),
            ("0", Code::Numpad0),
        ] {
            assert_eq!(zoom(letter(sign), code), 0.0);
        }
        // "è" writes nothing with Ctrl.
        let other = press(letter("è"), Code::Digit7, CTRL, None);
        assert_eq!(deed(other, false, false), None);
    }
}
