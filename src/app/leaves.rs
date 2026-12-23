//! What the hand shows: the cards, or what there is to do before there are
//! cards, or why there are none.

use super::deck::{self, Detail};
use super::{App, Reading};
use crate::desktop::shortcuts::Shortcut;
use crate::engine::control::Refusal;
use crate::engine::service::State as Service;
use crate::engine::{Card, Face};
use crate::i18n::{t, t_with};
use crate::ui::faces::{self, Leaf, Picture};
use crate::{NAME, wording};
use iced::{Color, Size};

/// What there is to do before the first copy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Start,
    Shortcut,
    Secrets,
}

const STEPS: [Step; 3] = [Step::Start, Step::Shortcut, Step::Secrets];

/// Enough outlines for a wide screen.
const GHOSTS: usize = 24;

impl App {
    /// What the hand shows, and the place of what is raised. `now` is in seconds
    /// since 1970.
    pub fn leaves(&self, now: i64) -> (Vec<Leaf<'_>>, usize) {
        let mut leaves = self.present(now);
        if let Some(card) = self.close_up.as_ref().map(|open| &open.card)
            && let Some(leaf) = leaves.get_mut(self.chosen())
        {
            let is_gone = leaf.key != card.id.number() as u64;
            leaf.long_note = if is_gone {
                // It is still being written. The next card has its place, and
                // must not be taken for it.
                leaf.pinned = None;
                t("refusal_no_card").to_string()
            } else {
                whence(card, now)
            };
        }
        let chosen = self.chosen();
        let Some(absent) = self.absent(now) else {
            return (leaves, chosen);
        };
        // It stands where the card of the last copy would.
        let pins = self.deck.pins();
        if self.deck.found().len() == pins {
            // The outlines of an empty hand make room for it.
            leaves.truncate(pins);
            leaves.extend(std::iter::once(absent).chain(ghosts(None)));
            return (leaves, chosen);
        }
        leaves.insert(pins, absent);
        (leaves, if chosen < pins { chosen } else { chosen + 1 })
    }

    /// How many of the first leaves are pinned cards, and whether they are fanned
    /// out although none of them is raised: a search can have found them, or the
    /// user lifted some.
    pub fn pins(&self) -> (usize, bool) {
        let has_lifted = self.cards_of(self.lifted()).any(|card| card.pinned);
        (
            self.deck.pins(),
            has_lifted || !self.deck.typed().is_empty(),
        )
    }

    /// The place of a leaf that was touched.
    pub(super) fn place_of(&self, key: u64) -> Option<usize> {
        let (pins, steps) = (self.deck.pins(), self.steps().len());
        if let Some(step) = (0..steps).find(|step| step_key(*step) == key) {
            return Some(pins + step);
        }
        let mut cards = self.deck.found();
        let card = cards.position(|card| card.id.number() as u64 == key)?;
        Some(if card < pins { card } else { steps + card })
    }

    fn present(&self, now: i64) -> Vec<Leaf<'_>> {
        match &self.reading {
            Reading::Coming => ghosts(None),
            Reading::Failed(problem) => ghosts(Some(wording::storage(problem))),
            Reading::Here if self.shows_steps() => {
                let mut leaves: Vec<_> = self.cards(now).collect();
                let steps = self.steps().iter().enumerate();
                let steps = steps.map(|(place, step)| self.step(place, *step));
                let pins = self.deck.pins();
                leaves.splice(pins..pins, steps);
                if self.deck.is_empty() {
                    leaves.extend(ghosts(None));
                }
                leaves
            }
            Reading::Here if self.deck.is_empty() => ghosts(Some(t("hand_empty").to_string())),
            Reading::Here if self.deck.found().len() == 0 && self.deck.cannot_search() => {
                ghosts(Some(t("hand_cannot_search").to_string()))
            }
            Reading::Here
                if self.deck.found().len() == 0 && self.deck.query().is_only_a_filter() =>
            {
                ghosts(Some(t("hand_nothing_of_kind").to_string()))
            }
            Reading::Here if self.deck.found().len() == 0 => {
                let key = if self.deck.has_unread_ends() {
                    "hand_nothing_found_in_starts"
                } else {
                    "hand_nothing_found"
                };
                ghosts(Some(t_with(key, &[("words", self.deck.typed())])))
            }
            Reading::Here => {
                let mut leaves: Vec<_> = self.cards(now).collect();
                // After a clearing, only the pinned cards are left.
                if self.deck.typed().is_empty() && leaves.len() == self.deck.pins() {
                    leaves.extend(ghosts(Some(t("hand_empty").to_string())));
                }
                leaves
            }
        }
    }

    fn cards(&self, now: i64) -> impl Iterator<Item = Leaf<'_>> {
        let (pins, steps) = (self.deck.pins(), self.steps().len());
        let cards = self.deck.found().enumerate();
        cards.map(move |(place, card)| {
            // The pinned cards have none: the first one is always the last copy.
            let number = (place >= pins).then(|| steps + place - pins + 1);
            // The numbers tell the order of the lifted cards, as long as there are.
            let number = if self.lifted().is_empty() {
                number
            } else {
                self.place_in_lift(card.id)
            };
            let mut leaf = self.leaf(number, card, now);
            if place.abs_diff(self.deck.chosen()) <= deck::READY {
                self.explain(&mut leaf, card);
            }
            leaf
        })
    }

    /// The last line of a card says why the search finds it, when nothing else
    /// on it does.
    fn explain(&self, leaf: &mut Leaf<'_>, card: &Card) {
        let name = leaf.name.unwrap_or_default();
        let of_face: [&str; 3] = match &leaf.face {
            faces::Face::Text(text) => [text, "", ""],
            faces::Face::Link { host, path, title } => [host, path, title],
            faces::Face::Colour { code, .. } => [code, "", ""],
            faces::Face::Picture { title, .. } if leaf.has_own_title => [title, "", ""],
            faces::Face::Files { title, .. } if leaf.has_own_title => [title, "", ""],
            _ => [""; 3],
        };
        let source = card.source.as_ref().map_or("", |source| &source.name);
        let is_named = !self.deck.query().marks(source).is_empty();
        let reason = |note: &str| {
            let source = if note.contains(source) { source } else { "" };
            let shown = of_face.into_iter().chain([source, name]);
            self.deck.hidden_reason(card.id, shown).map(str::to_string)
        };
        let (note, long_note) = (reason(&leaf.note), reason(&leaf.long_note));
        leaf.has_own_note = is_named || note.is_some() || long_note.is_some();
        leaf.note = note.unwrap_or(std::mem::take(&mut leaf.note));
        leaf.long_note = long_note.unwrap_or(std::mem::take(&mut leaf.long_note));
    }

    fn leaf<'a>(&'a self, number: Option<usize>, card: &'a Card, now: i64) -> Leaf<'a> {
        let age = wording::age(now - card.copied_at);
        let source = card.source.as_ref().map(|source| source.name.as_str());
        let detail = self.deck.detail(card.id);
        // The kind of the card, and where it comes from if there is room.
        let about = |kind: &str| match source {
            Some(source) => format!("{kind}, {source}, {age}"),
            None => format!("{kind}, {age}"),
        };
        let from = |kind: &str| format!("{}, {age}", source.unwrap_or(kind));
        // It takes the place of a title, which goes in the last line then.
        let name = card.name.as_deref();

        let (face, note, long_note) = match &card.face {
            Face::Text { start, lines, .. } => {
                let note = from(t("kind_text"));
                let long_note = if *lines > 1 {
                    let lines = t_with("kind_lines", &[("count", &lines.to_string())]);
                    format!("{lines}, {note}")
                } else {
                    note.clone()
                };
                let shown = self.deck.extract(card.id).unwrap_or(start);
                (faces::Face::Text(shown), note, long_note)
            }
            Face::Link { host, path } => {
                let kind = t("kind_link");
                let title = card.page.as_ref().and_then(|page| page.title.as_deref());
                let title = title.unwrap_or_default();
                let face = faces::Face::Link { host, path, title };
                (face, format!("{kind}, {age}"), about(kind))
            }
            Face::Colour { text, rgba } => {
                let kind = name.map_or(t("kind_colour"), |_| text);
                let [red, green, blue, opacity] = *rgba;
                let face = faces::Face::Colour {
                    code: name.unwrap_or(text),
                    color: Color::from_rgba8(red, green, blue, f32::from(opacity) / 255.0),
                };
                (face, format!("{kind}, {age}"), about(kind))
            }
            Face::Picture {
                name: own_name,
                size,
            } => {
                let title = name
                    .or(own_name.as_deref())
                    .map_or(t("picture_without_name").into(), Into::into);
                let picture = match (detail, size) {
                    (Some(Detail::Picture(Some(small))), Some((width, height))) => Picture::Ready {
                        small: &small.picture,
                        size: small.size,
                        whole: Size::new(*width as f32, *height as f32),
                    },
                    (Some(Detail::Picture(None)), _) => Picture::Missing,
                    _ => Picture::Coming,
                };
                let note = match size {
                    Some((width, height)) => format!("{width} x {height}, {age}"),
                    None => format!("{}, {age}", t("picture_damaged")),
                };
                let long_note = match source {
                    Some(source) => format!("{note}, {source}"),
                    None => note.clone(),
                };
                (faces::Face::Picture { title, picture }, note, long_note)
            }
            Face::Files { count, first } => {
                let (names, lost) = match detail {
                    Some(Detail::Files { names, lost }) => (names.as_slice(), *lost),
                    _ => (&[][..], 0),
                };
                let own_title = if *count == 1 {
                    first.clone()
                } else {
                    t_with("kind_files", &[("count", &count.to_string())])
                };
                let note = if lost > 0 {
                    let words = if lost == *count {
                        t("files_lost").to_string()
                    } else {
                        t_with("files_some_lost", &[("count", &lost.to_string())])
                    };
                    format!("{words}, {age}")
                } else {
                    from(t("kind_file"))
                };
                let note = match name {
                    Some(_) => format!("{own_title}, {note}"),
                    None => note,
                };
                let face = faces::Face::Files {
                    title: name.map_or(own_title, str::to_string),
                    names,
                    count: *count,
                    lost: lost > 0,
                };
                (face, note.clone(), note)
            }
        };
        Leaf {
            key: card.id.number() as u64,
            number,
            pinned: Some(card.pinned),
            face,
            note,
            long_note,
            name: name.filter(|_| matches!(card.face, Face::Text { .. } | Face::Link { .. })),
            is_going: self
                .forgetting
                .is_some_and(|forgetting| forgetting.takes(card)),
            is_formatted: card.is_formatted,
            is_lifted: self.place_in_lift(card.id).is_some(),
            has_own_title: match &card.face {
                _ if name.is_some() => true,
                Face::Picture { name, .. } => name.is_some(),
                Face::Files { count, .. } => *count == 1,
                _ => true,
            },
            has_own_note: false,
        }
    }

    pub fn shows_steps(&self) -> bool {
        self.reading == Reading::Here && self.is_new
    }

    /// The steps that show, before the cards.
    pub(super) fn steps(&self) -> &'static [Step] {
        match self.shows_steps() {
            false => &[],
            // The others would lead nowhere.
            true if self.cannot_work_here() => &STEPS[..1],
            true => &STEPS,
        }
    }

    /// This system or this desktop does not let Tachy follow the clipboard.
    pub fn cannot_work_here(&self) -> bool {
        self.not_offered || matches!(self.daemon, Some(Err(Refusal::NotOnThisSystem)))
    }

    /// Of the button that copies the line of the shortcut, or its command where
    /// the desktop has no file for it.
    pub(super) fn copy_label(&self) -> &'static str {
        if self.desktop.file().is_some() {
            "copy_line"
        } else {
            "copy_command"
        }
    }

    fn step(&self, place: usize, step: Step) -> Leaf<'static> {
        let (icon, title, words, action) = match step {
            Step::Start => self.start_step(),
            Step::Shortcut => {
                let words = match self.desktop.file() {
                    Some(file) => t_with("step_shortcut_line", &[("file", file)]),
                    None => t("step_shortcut_command").to_string(),
                };
                let copied = self.copied.as_deref() == Some(&self.toggle_line());
                let action = t(if copied { "copied" } else { self.copy_label() });
                let keys = keys_label(Shortcut::Toggle);
                ('\u{f11c}', keys, words, Some(action))
            }
            Step::Secrets => (
                '\u{f023}',
                t("step_secrets").to_string(),
                t("step_secrets_words").to_string(),
                Some(t("step_secrets_action")),
            ),
        };
        Leaf {
            key: step_key(place),
            number: Some(place + 1),
            pinned: None,
            face: faces::Face::Step {
                icon,
                title,
                words,
                action: action.map(str::to_string),
            },
            note: String::new(),
            long_note: String::new(),
            has_own_title: false,
            has_own_note: false,
            name: None,
            is_going: false,
            is_formatted: false,
            is_lifted: false,
        }
    }

    fn start_step(&self) -> (char, String, String, Option<&'static str>) {
        const CLIPBOARD: char = '\u{f328}';
        let say = |title: &str, words: String| (CLIPBOARD, t(title).to_string(), words, None);
        if matches!(self.daemon, Some(Ok(_))) {
            return (
                '\u{f00c}',
                t("step_started").into(),
                t("hand_empty").into(),
                None,
            );
        }
        if self.turn.is_some() {
            return say("step_start", t("step_starting").to_string());
        }
        if matches!(self.daemon, Some(Err(Refusal::NotOnThisSystem))) {
            return say(
                "step_not_on_this_system",
                wording::refusal(&Refusal::NotOnThisSystem),
            );
        }
        if self.not_offered {
            return say(
                "step_not_here",
                t_with("stop_not_offered", &[("name", NAME)]),
            );
        }
        if self.service == Some(Service::Unsupported) {
            let words = match self.desktop.file() {
                Some(file) => t_with("step_start_line", &[("file", file)]),
                None => t("step_start_command").to_string(),
            };
            return (
                CLIPBOARD,
                t("step_start").to_string(),
                words,
                Some(t(self.copy_label())),
            );
        }
        (
            CLIPBOARD,
            t("step_start").to_string(),
            t_with(
                "step_start_words",
                &[
                    ("name", NAME),
                    ("duration", &wording::duration(self.prefs.history.hours)),
                ],
            ),
            Some(t("start")),
        )
    }

    pub fn toggle_line(&self) -> String {
        self.line_for(Shortcut::Toggle)
    }

    pub fn line_for(&self, shortcut: Shortcut) -> String {
        self.desktop.bind(shortcut, &self.program)
    }

    pub fn start_line(&self) -> String {
        self.desktop.start(&self.program)
    }
}

/// The last line of a card that is seen from close.
fn whence(card: &Card, now: i64) -> String {
    let mut words = vec![wording::age(now - card.copied_at)];
    // Of files, only their names are kept. How large they are is said above.
    if !matches!(card.face, Face::Files { .. }) {
        words.push(wording::size(card.bytes));
    }
    if let Some(source) = &card.source {
        // The window that had the keyboard: a good guess.
        words.insert(0, t_with("close_from", &[("source", &source.name)]));
    }
    words.join(", ")
}

/// With the names of the keys on the user's keyboard.
pub fn keys_label(shortcut: Shortcut) -> String {
    shortcut.keys().replace("Shift", t("key_shift"))
}

/// The number of a card is a time, far below.
fn step_key(place: usize) -> u64 {
    u64::MAX - place as u64
}

fn ghosts(words: Option<String>) -> Vec<Leaf<'static>> {
    let words = std::iter::once(words).chain(std::iter::repeat(None));
    words
        .take(GHOSTS)
        .enumerate()
        .map(|(place, words)| Leaf {
            key: u64::MAX - 100 - place as u64,
            number: None,
            pinned: None,
            face: faces::Face::Ghost(words),
            note: String::new(),
            long_note: String::new(),
            has_own_title: false,
            has_own_note: false,
            name: None,
            is_going: false,
            is_formatted: false,
            is_lifted: false,
        })
        .collect()
}
