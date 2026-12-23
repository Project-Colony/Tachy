//! What the raised card shows from close. The card itself, with its number, its
//! last line and its signs, is drawn by the hand.

use crate::app::close_up::{CloseUp, EDITOR, View};
use crate::app::draft::Draft;
use crate::app::programs::Errand;
use crate::app::{App, Message};
use crate::engine::change::Change;
use crate::engine::files::{Seen, State};
use crate::engine::{Card, Face, notation};
use crate::i18n::{t, t_with};
use crate::ui::Look;
use crate::ui::controls::{
    bold, choice, notation as notation_row, outline, pill, without_keys, words,
};
use crate::ui::files::Rows;
use crate::ui::fit::{fit, measure};
use crate::ui::lens::Lens;
use crate::ui::look::mix;
use crate::ui::paper::Written;
use crate::ui::reel::Reel;
use crate::ui::zoom::{Move, Zoom};
use crate::wording;
use iced::alignment::Vertical;
use iced::keyboard::key::Named;
use iced::widget::text_editor::{self, Binding, KeyPress, TextEditor};
use iced::widget::{Column, Row, column, container, row, space, text};
use iced::{Border, Element, Font, Length, Padding, Size, border};

/// The margins of the content, in the design. The badge is in the corner on the
/// right, the last line of the card under the content.
const SIDE: f32 = 20.0;
const TOP: f32 = 15.0;
const CORNER: f32 = 40.0;
const NOTE: f32 = 34.0;
const TITLE: f32 = 24.0;
const GAP: f32 = 9.0;
/// The size of a text to read.
const BODY: f32 = 14.0;
/// The same for a few words, which have all the room.
const LARGE_BODY: f32 = 19.0;
const SHORT: usize = 120;
/// Under this height there is no room for more than the content.
const LOW: f32 = 250.0;
/// Under this one, not for the small changes either.
const LOW_FOR_CHANGES: f32 = 330.0;

/// The key of its words, and what it does.
type Button = (&'static str, Option<Message>);

struct Sheet<'a> {
    app: &'a App,
    look: Look,
    card: &'a Card,
    /// What a line can take.
    room: f32,
    height: f32,
}

/// `size` is that of the card. `None` until there is something to show.
pub fn view<'a>(app: &'a App, look: &Look, size: Size) -> Option<Element<'a, Message>> {
    let open = app.close_up.as_ref()?;
    let card = &open.card;
    if matches!(open.view, View::Coming) {
        return None;
    }
    let sheet = Sheet {
        app,
        look: look.on_raised(),
        card,
        room: (size.width - 2.0 * look.px(SIDE)).max(1.0),
        height: size.height / look.typo.scale,
    };
    let content = match &open.draft {
        Some(draft) => sheet.editor(draft),
        None => sheet.content(open),
    };
    let padding = Padding {
        top: look.px(TOP),
        right: look.px(SIDE),
        bottom: look.px(NOTE),
        left: look.px(SIDE),
    };
    let content = container(content.spacing(look.px(GAP)));
    Some(content.padding(padding).into())
}

impl<'a> Sheet<'a> {
    fn is_low(&self) -> bool {
        self.height < LOW
    }

    /// The first line: what it is, and beside it how much. The name of the card
    /// comes before both.
    fn title(&self, title: &str, about: String) -> Row<'a, Message> {
        let look = &self.look;
        let (title, about) = match &self.card.name {
            Some(name) => (name.as_str(), format!("{title}, {about}")),
            None => (title, about),
        };
        let ink = look.on(look.ground);
        let long = |words: &str, font: Font, size| {
            measure(words, font, look.size(size), f32::INFINITY).width
        };
        let room = self.room - look.px(CORNER);
        let about_width = long(&about, look.typo.regular, 12.0) + look.px(12.0);
        let title_room = (room - about_width).max(room * 0.5);
        let title = fit(title, look.typo.bold, look.size(15.0), title_room, 1);
        let about_room = (room - long(&title, look.typo.bold, 15.0) - look.px(12.0)).max(1.0);
        let about = fit(&about, look.typo.regular, look.size(12.0), about_room, 1);
        let one_line = text::Wrapping::None;
        row![
            bold(look, title, 15.0, ink.heading).wrapping(one_line),
            words(look, about, 12.0, ink.muted).wrapping(one_line),
        ]
        .spacing(look.px(12.0))
        .align_y(Vertical::Center)
        .height(look.px(TITLE))
    }

    /// One line of small words, shortened in the middle.
    fn small(&self, content: &str) -> Element<'a, Message> {
        let look = &self.look;
        let content = fit(content, look.typo.regular, look.size(12.0), self.room, 1);
        words(look, content, 12.0, look.on(look.ground).muted)
            .wrapping(text::Wrapping::None)
            .into()
    }

    fn content(&self, open: &'a CloseUp) -> Column<'a, Message> {
        let look = &self.look;
        let query = self.app.deck.query();
        let lines = Column::new();
        let lines = match &open.view {
            View::Coming => lines,
            View::Text {
                text, paper, first, ..
            } => {
                if let Face::Colour { text, rgba } = &self.card.face {
                    lines
                        .push(self.title(text, t("kind_colour").to_string()))
                        .push(self.colour(*rgba))
                } else {
                    let is_short = text.len() <= SHORT && paper.count() <= 3;
                    let size = if is_short { LARGE_BODY } else { BODY };
                    let written = Written::new(paper, look, query, size);
                    let reel = Reel::new(look, written, open.card.id.number() as u64);
                    lines
                        .push(self.title_of_text(text, paper.count()))
                        .push(reel.starting_at(*first))
                }
            }
            View::Picture(zoom) => lines
                .push(self.title_of_picture(Some(zoom)))
                .push(self.lens(zoom)),
            View::NoPicture => {
                let ink = look.on(look.ground);
                let words = words(look, t("picture_not_shown"), 13.0, ink.text);
                lines
                    .push(self.title_of_picture(None))
                    .push(container(words).center(Length::Fill))
            }
            View::Files(files) => {
                let rows = Reel::new(
                    look,
                    Rows::new(files, look, query),
                    open.card.id.number() as u64,
                );
                lines.push(self.title_of_files(files)).push(rows)
            }
        };
        if self.is_low() {
            return lines;
        }
        let page = self
            .card
            .page
            .as_ref()
            .and_then(|page| page.address.as_deref());
        lines
            .push(page.map(|address| self.small(&t_with("close_page", &[("address", address)]))))
            .push(self.changes(open))
            .push(self.actions())
    }

    fn title_of_text(&self, text: &str, lines: usize) -> Row<'a, Message> {
        let letters = wording::number(text.chars().count());
        let mut letters = t_with("close_letters", &[("count", &letters)]);
        if self.card.is_formatted {
            letters = format!("{letters}, {}", t("close_formatted"));
        }
        let about = match lines {
            0 | 1 => letters,
            lines => {
                let lines = t_with("kind_lines", &[("count", &wording::number(lines))]);
                format!("{lines}, {letters}")
            }
        };
        match &self.card.face {
            Face::Link { host, .. } => {
                let title = self
                    .card
                    .page
                    .as_ref()
                    .and_then(|page| page.title.as_deref());
                match title {
                    Some(title) => self.title(title, host.clone()),
                    None => self.title(host, t("kind_link").to_string()),
                }
            }
            _ => self.title(t("close_text"), about),
        }
    }

    fn title_of_picture(&self, zoom: Option<&Zoom>) -> Row<'a, Message> {
        let look = &self.look;
        let Face::Picture { name, size } = &self.card.face else {
            return row![];
        };
        let name = name.as_deref().unwrap_or(t("picture_without_name"));
        let size = match size {
            Some((width, height)) => format!("{width} x {height}"),
            None => t("picture_damaged").to_string(),
        };
        let title = self.title(name, size).width(Length::Fill);
        let Some(zoom) = zoom.filter(|_| !self.is_low()) else {
            return title;
        };
        let scale = zoom.scale();
        let percent = format!("{} %", (scale * 100.0).round());
        let ink = look.on(look.ground);
        let is_full = !zoom.is_whole() && (scale - 1.0).abs() < 0.001;
        let part = |label: &str, is_on, change| choice(look, label, is_on, Message::Zoom(change));
        row![
            title.width(Length::Fill),
            words(look, percent, 12.0, ink.muted).wrapping(text::Wrapping::None),
            part(t("zoom_whole"), zoom.is_whole(), Move::ShowWhole),
            part(t("zoom_full"), is_full, Move::ShowFull),
            space().width(look.px(CORNER - 8.0)),
        ]
        .spacing(look.px(8.0))
        .align_y(Vertical::Center)
    }

    fn lens(&self, zoom: &'a Zoom) -> Element<'a, Message> {
        let look = &self.look;
        let ground = mix(look.ground, look.line, 0.45);
        Lens::new(look, zoom, ground, Message::Zoom).into()
    }

    fn title_of_files(&self, files: &[Seen]) -> Row<'a, Message> {
        let count = |state: fn(&State) -> bool| files.iter().filter(|it| state(&it.state)).count();
        let bytes = files.iter().map(|file| match file.state {
            State::File(bytes) => bytes,
            _ => 0,
        });
        let mut about = Vec::new();
        if count(|state| matches!(state, State::File(_))) > 0 {
            about.push(wording::size(bytes.sum()));
        }
        let gone = count(|state| *state == State::Gone);
        if gone > 0 {
            about.push(t_with("files_some_lost", &[("count", &gone.to_string())]));
        }
        // The lines name it when there is more than one.
        if let [first, rest @ ..] = files
            && rest.iter().all(|file| file.folder == first.folder)
        {
            about.push(t_with("files_in", &[("folder", &first.folder)]));
        }
        let title = match files {
            [file] => file.name.clone(),
            _ => t_with("kind_files", &[("count", &files.len().to_string())]),
        };
        self.title(&title, about.join(", "))
    }

    /// The colour, and the ways to write it. Each one makes a card.
    fn colour(&self, rgba: [u8; 4]) -> Element<'a, Message> {
        let look = &self.look;
        let [red, green, blue, opacity] = rgba;
        let color = iced::Color::from_rgba8(red, green, blue, f32::from(opacity) / 255.0);
        let edge = mix(color, colony_ui::contrast_on(look.ground), 0.18);
        let look_of = *look;
        let is_narrow = self.room < look.px(500.0);
        let swatch = container(space())
            .width(if is_narrow {
                Length::Fixed(look.px(36.0))
            } else {
                Length::FillPortion(2)
            })
            .height(Length::Fill)
            .style(move |_theme| container::Style {
                background: Some(color.into()),
                border: border::rounded(look_of.px(8.0)).color(edge).width(1.0),
                ..container::Style::default()
            });
        let Face::Colour { text, .. } = &self.card.face else {
            return swatch.into();
        };
        let (swatch_room, gap) = if is_narrow {
            (look.px(36.0), look.px(6.0))
        } else {
            (self.room * 0.4, look.px(18.0))
        };
        // Five of them on a low card too.
        let between = if self.is_low() { 3.0 } else { 6.0 };
        let left = self.height - TOP - TITLE - GAP - NOTE;
        let height = ((left - 4.0 * between) / 5.0).clamp(1.0, 28.0);
        let room = Size::new(self.room - swatch_room - gap, look.px(height));
        let rows = notation::all(rgba).map(|(name, code)| {
            let is_this = code == *text;
            let note = (is_this && !is_narrow).then(|| t("notation_this"));
            let make = (!is_this).then(|| Message::Make(code.clone()));
            notation_row(look, (!is_narrow).then_some(name), &code, note, room, make).into()
        });
        let lead = words(look, t("close_changes"), 12.0, look.on(look.ground).muted);
        let rows = Column::new()
            .push((!self.is_low()).then_some(lead))
            .extend(rows)
            .spacing(look.px(between));
        let rows = container(rows)
            .width(Length::FillPortion(3))
            .center_y(Length::Fill);
        row![swatch, rows].spacing(gap).height(Length::Fill).into()
    }

    /// The small changes that would do something.
    fn changes(&self, open: &CloseUp) -> Option<Element<'a, Message>> {
        let View::Text { changes, .. } = &open.view else {
            return None;
        };
        let is_colour = matches!(self.card.face, Face::Colour { .. });
        if changes.is_empty() || is_colour || self.height < LOW_FOR_CHANGES {
            return None;
        }
        let buttons = changes.iter().map(|change| {
            let label = match change {
                Change::OneLine => "change_one_line",
                Change::Trimmed => "change_trimmed",
                Change::Untracked => "change_untracked",
                Change::Quoted => "change_quoted",
            };
            (label, Some(Message::Change(*change)))
        });
        Some(self.buttons(Some(t("close_changes")), None, buttons.collect()))
    }

    /// Buttons on one line, the main one first. Their keys are left out when there
    /// is no room for them, and the line wraps when even that is too long.
    fn buttons(
        &self,
        lead: Option<&'static str>,
        main: Option<Button>,
        others: Vec<Button>,
    ) -> Element<'a, Message> {
        let look = &self.look;
        let gap = look.px(8.0);
        let long =
            |words: &str, font| measure(words, font, look.size(12.0), f32::INFINITY).width + gap;
        let taken = |label: fn(&'static str) -> &'static str| {
            let lead = lead.map_or(0.0, |lead| long(lead, look.typo.regular));
            let main = main
                .iter()
                .map(|(name, _)| look.px(32.0) + long(label(t(name)), look.typo.bold));
            let others = others
                .iter()
                .map(|(name, _)| look.px(24.0) + long(label(t(name)), look.typo.regular));
            lead + main.sum::<f32>() + others.sum::<f32>()
        };
        let has_room = taken(|label| label) <= self.room + gap;
        let wraps = taken(without_keys) > self.room + gap;
        let label = |name| {
            let label = t(name);
            if has_room { label } else { without_keys(label) }
        };

        let ink = look.on(look.ground);
        let lead = lead.map(|lead| words(look, lead, 12.0, ink.muted).into());
        let main = main.map(|(name, message)| pill(look, label(name), message).into());
        let others = others
            .into_iter()
            .map(|(name, message)| outline(look, label(name), message).into());
        let line = Row::with_children(lead.into_iter().chain(main).chain(others));
        let line = line.spacing(gap).align_y(Vertical::Center);
        if !wraps {
            return line.into();
        }
        // iced leaves the space between the lines out of their height.
        container(line.wrap().vertical_spacing(gap))
            .padding(Padding::ZERO.bottom(gap))
            .into()
    }

    fn actions(&self) -> Element<'a, Message> {
        let card = self.card;
        let is_text = matches!(
            card.face,
            Face::Text { .. } | Face::Link { .. } | Face::Colour { .. }
        );
        let open = match &card.face {
            Face::Link { .. } => Some("act_open_link"),
            _ if card
                .page
                .as_ref()
                .is_some_and(|page| page.address.is_some()) =>
            {
                Some("act_open_page")
            }
            _ => None,
        };
        let is_files = matches!(card.face, Face::Files { .. });
        let is_picture = matches!(card.face, Face::Picture { .. });
        let app = self.app;
        let tools = &app.tools;
        let errand = |label, errand| (label, Some(Message::Errand(errand)));
        // It says how to get tesseract when it is not there.
        let read = (!app.is_reading_text()).then_some(Message::ReadText);
        let moves = |steps| app.can_move_pin(steps).then_some(Message::MovePin(steps));
        // These two copy, whatever Enter does.
        let (copy, copy_plain) = if app.enter_pastes() {
            ("act_copy_shift", "act_copy_plain_shift")
        } else {
            ("act_copy", "act_copy_plain")
        };
        let others = [
            card.is_formatted
                .then_some((copy_plain, Some(Message::Take { plain: true }))),
            is_text.then_some(("act_edit", Some(Message::EditText))),
            (!is_files).then_some(("act_save", Some(Message::Save))),
            open.map(|label| (label, Some(Message::Open))),
            is_picture.then_some(("act_read_text", read)),
            (is_picture && tools.photogenic.is_some())
                .then(|| errand("act_annotate", Errand::Annotate)),
            (is_files && tools.has_file_manager).then(|| errand("act_show", Errand::Show)),
            tools
                .tetrapod
                .is_some()
                .then(|| errand("act_send", Errand::Send)),
            Some(("act_name", Some(Message::Name))),
            card.pinned.then(|| ("act_pin_left", moves(-1))),
            card.pinned.then(|| ("act_pin_right", moves(1))),
        ];
        let copy = (copy, Some(Message::Take { plain: false }));
        self.buttons(None, Some(copy), others.into_iter().flatten().collect())
    }

    fn editor(&self, draft: &'a Draft) -> Column<'a, Message> {
        let look = self.look;
        let ink = look.on(look.ground);
        let field = mix(look.ground, look.card, 0.75);
        let editor = TextEditor::new(draft.content())
            .id(EDITOR)
            .on_action(Message::Write)
            .key_binding(binding)
            .font(look.typo.regular)
            .size(look.size(BODY))
            .height(Length::Fill)
            .padding(Padding::from([look.px(8.0), look.px(10.0)]))
            .style(move |_theme, status| {
                let is_on = matches!(status, text_editor::Status::Focused { .. });
                text_editor::Style {
                    background: field.into(),
                    border: Border {
                        color: if is_on { look.accent } else { look.edge() },
                        width: 1.5,
                        radius: look.px(6.0).into(),
                    },
                    placeholder: ink.faint,
                    value: look.on(field).text,
                    selection: look.mark_on(field),
                }
            });
        let letters = wording::number(draft.text().chars().count());
        let about = t_with("close_letters", &[("count", &letters)]);
        let keep = draft.is_changed().then_some(Message::KeepDraft);
        let others = vec![
            ("edit_undo", draft.can_undo().then_some(Message::Undo)),
            ("edit_redo", draft.can_redo().then_some(Message::Redo)),
            ("edit_cancel", Some(Message::LeaveDraft)),
        ];
        let buttons = self.buttons(None, Some(("edit_keep", keep)), others);
        column![self.title(t("edit_title"), about), editor, buttons]
    }
}

/// The keys of the editor. What is left alone goes to the hand: Escape, Tab.
fn binding(press: KeyPress) -> Option<Binding<Message>> {
    use text_editor::Status;
    if !matches!(press.status, Status::Focused { .. }) {
        return None;
    }
    let keys = press.modifiers;
    if let iced::keyboard::Key::Named(named) = &press.key {
        match named {
            Named::Escape | Named::Tab => return None,
            Named::Enter if keys.command() => return Some(Binding::Custom(Message::KeepDraft)),
            _ => {}
        }
    }
    if keys.command() && !keys.alt() {
        let letter = press.key.to_latin(press.physical_key);
        let message = match letter.map(|letter| letter.to_ascii_lowercase()) {
            Some('z') if keys.shift() => Some(Message::Redo),
            Some('z') => Some(Message::Undo),
            Some('y') => Some(Message::Redo),
            Some('s') => Some(Message::KeepDraft),
            Some('c') => Some(Message::CopyPart { cuts: false }),
            Some('x') => Some(Message::CopyPart { cuts: true }),
            _ => None,
        };
        if let Some(message) = message {
            return Some(Binding::Custom(message));
        }
    }
    Binding::from_key_press(press)
}
