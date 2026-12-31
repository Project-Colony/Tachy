//! Invented cards for the tests: the hand of the design, and what does not fit
//! in it.

use super::close_up::Content;
use super::deck::{Detail, Small};
use super::{App, Message, Setup, SharedEnding, Surface};
use crate::desktop::shortcuts::Desktop;
use crate::engine::card::Source;
use crate::engine::change::Change;
use crate::engine::control::{Became, LastCopy, NotKept, Status};
use crate::engine::files::{Seen, State};
use crate::engine::page::Page;
use crate::engine::programs::Program;
use crate::engine::search::{Index, Words};
use crate::engine::service::State as Service;
use crate::engine::{Card, CardId, Face, Places, history, recognise};
use crate::i18n::{Locale, set_locale};
use crate::preferences::Prefs;
use crate::ui::paper::Paper;
use crate::ui::zoom::Whole;
use iced::Size;
use iced::advanced::graphics::text::font_system;
use iced::widget::image::Handle;
use image::RgbaImage;
use std::borrow::Cow;
use std::sync::{Arc, Mutex, Once, PoisonError};

/// Over the screen of the design.
pub const OVERLAY: Surface = Surface::Overlay(Size::new(1160.0, 560.0));

/// Runs `test` alone: the theme, the sizes and the language belong to the whole
/// process. It starts and ends as the design is: Tachy, in French.
pub fn with_globals<T>(test: impl FnOnce() -> T) -> T {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    static FONTS: Once = Once::new();
    let _lock = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    FONTS.call_once(|| {
        let mut fonts = font_system().write().unwrap();
        for font in colony_ui::fonts::BYTES {
            fonts.load_font(Cow::Borrowed(font));
        }
    });
    let reset = || {
        Prefs::default().standard.apply();
        set_locale(Locale::Fr);
    };
    reset();
    let result = test();
    super::driver::let_go();
    reset();
    result
}

pub fn id(number: i64) -> CardId {
    serde_json::from_value(number.into()).unwrap()
}

/// A card copied `ago` seconds ago.
pub fn card(number: i64, ago: i64, source: Option<&str>, face: Face) -> Card {
    let bytes = match &face {
        Face::Text { cut: true, .. } => POEM.len() * 40,
        Face::Text { start, .. } => start.len(),
        Face::Colour { text, .. } => text.len(),
        Face::Link { host, path } => "https://".len() + host.len() + 1 + path.len(),
        Face::Picture { size, .. } => size.map_or(4000, |(width, height)| {
            // What a PNG of such a picture takes.
            300 + width as usize * height as usize / 6
        }),
        Face::Files { count, .. } => 60 * count,
    };
    Card {
        id: id(number),
        copied_at: history::now() - ago,
        pinned: false,
        place: number,
        name: None,
        bytes: bytes as u64,
        source: source.map(|name| Source {
            name: name.into(),
            class: name.into(),
        }),
        page: None,
        is_formatted: false,
        face,
    }
}

/// One that can go on the list of those never kept.
pub fn program(name: &str) -> Program {
    let class = name.to_lowercase();
    Program {
        name: name.into(),
        classes: vec![class.clone()],
        class,
    }
}

pub fn text(number: i64, content: &str) -> Card {
    card(
        number,
        65 * (number + 1),
        Some("Ghostty"),
        recognise::text(content),
    )
}

pub fn picture(number: i64, name: Option<&str>) -> Card {
    let face = Face::Picture {
        name: name.map(str::to_string),
        size: Some((1920, 1080)),
    };
    card(number, 65 * (number + 1), None, face)
}

pub fn index(texts: &[&str]) -> Index {
    let mut index = Index::default();
    for (number, text) in texts.iter().enumerate() {
        let words = Words {
            content: text,
            ..Words::default()
        };
        index.add(id(number as i64), &words);
    }
    index
}

/// What the engine reads of these cards.
pub fn index_of(cards: &[Card]) -> Index {
    let mut index = Index::default();
    for card in cards {
        let content = match &card.face {
            Face::Text { start, .. } => start.clone(),
            Face::Link { host, path } => format!("https://{host}/{path}?ref=accueil"),
            Face::Colour { text, .. } => text.clone(),
            Face::Picture { name, .. } => name.clone().unwrap_or_default(),
            Face::Files { count, first } => std::iter::once(first.clone())
                .chain((2..=*count).map(|number| format!("photo-{number:02}.jpg")))
                .collect::<Vec<_>>()
                .join("\n"),
        };
        let page = card.page.clone().unwrap_or_default();
        let words = Words {
            content: &content,
            is_cut: false,
            name: card.name.as_deref().unwrap_or_default(),
            title: page.title.as_deref().unwrap_or_default(),
            address: page.address.as_deref().unwrap_or_default(),
            source: card.source.as_ref().map_or("", |source| &source.name),
        };
        index.add(card.id, &words);
    }
    index
}

/// The five cards of the design.
pub fn hand() -> Vec<Card> {
    let files = Face::Files {
        count: 3,
        first: "affiche.svg".into(),
    };
    vec![
        card(
            1,
            190,
            Some("terminal"),
            recognise::text("cargo test --locked"),
        ),
        Card {
            copied_at: history::now() - 730,
            ..picture(2, Some("capture-14-07.png"))
        },
        card(
            3,
            2410,
            Some("Firefox"),
            recognise::text("https://github.com/Project-Colony"),
        ),
        card(4, 3700, Some("Inkscape"), recognise::text("#ff7c1e")),
        card(5, 7300, Some("Xion"), files),
    ]
}

/// The last copy, a moment ago, without a card.
pub fn refused_copy(reason: NotKept) -> Option<LastCopy> {
    Some(LastCopy {
        at: history::now(),
        became: Became::Refused(reason),
    })
}

const POEM: &str = "La cigale, ayant chanté\ntout l’été,\nse trouva fort dépourvue\nquand la bise fut venue.\nPas un seul petit morceau\nde mouche ou de vermisseau.\nElle alla crier famine\nchez la fourmi sa voisine,\nla priant de lui prêter\nquelque grain pour subsister.\n\n";
const CODE: &str = "fn main() -> ExitCode {\n    i18n::set_locale(system_locale());\n    if let Some(code) = cli::answer() {\n        return code;\n    }\n    open::hand()\n}\n";

/// Everything that a hand can hold, and what is too long for it.
pub fn full_hand() -> Vec<Card> {
    let mut cards = hand();
    let picture = |number, size, name: Option<&str>| {
        let face = Face::Picture {
            name: name.map(str::to_string),
            size,
        };
        card(number, 60 * number + 9000, Some("Photogenic"), face)
    };
    cards.extend([
        card(6, 8000, Some("Ghostty"), recognise::text(CODE)),
        card(7, 8100, Some("Levoire"), recognise::text(&POEM.repeat(40))),
        card(
            8,
            8200,
            Some("Un programme au nom vraiment très long"),
            recognise::text(&"a1b2c3d4".repeat(60)),
        ),
        card(
            9,
            8300,
            Some("Firefox"),
            recognise::text(
                "https://un.sous-domaine.particulierement.long.example.org/dossier/page-tres-longue.html",
            ),
        ),
        card(10, 9000, None, recognise::text("rgb(40 120 200 / 50%)")),
        picture(11, Some((32, 32)), Some("icone.png")),
        picture(12, Some((800, 6000)), None),
        picture(
            13,
            Some((3840, 2160)),
            Some("Capture d’écran du 22 décembre à 18 h 45 min 12 s.png"),
        ),
        picture(14, None, None),
        card(
            15,
            90_000,
            Some("Xion"),
            Face::Files {
                count: 1,
                first: "Rapport annuel 2026, version finale corrigée.odt".into(),
            },
        ),
        card(
            16,
            90_100,
            Some("Xion"),
            Face::Files {
                count: 12,
                first: "photo.jpg".into(),
            },
        ),
        card(17, 90_200, None, recognise::text("東京 🦊 naïve café")),
    ]);
    cards[1].pinned = true;
    cards[6].pinned = true;
    cards[8].page = Some(Page {
        address: Some("https://example.org/sommaire".into()),
        title: Some("Les pages très longues, chapitre premier".into()),
    });
    cards[11].page = Some(Page {
        address: Some("https://project-colony.example.org/galerie/2026".into()),
        title: None,
    });
    cards
}

/// The cards of the design after pinned ones, some of which have a name.
pub fn pinned_hand() -> Vec<Card> {
    let texts = [
        ("Adresse du bureau", "12 rue des Lilas\n69003 Lyon"),
        ("", "https://doc.rust-lang.org/std"),
        ("Bleu des titres", "#2c4a6e"),
        ("", "cargo clippy --all-targets -- -D warnings"),
        (
            "Formule de fin",
            "Je reste à votre disposition pour toute question.",
        ),
    ];
    let pins = (100..).zip(texts).map(|(number, (name, text))| Card {
        pinned: true,
        name: (!name.is_empty()).then(|| name.to_string()),
        copied_at: history::now() - 86_400 * (110 - number),
        ..self::text(number, text)
    });
    hand().into_iter().chain(pins).collect()
}

/// The mountains of the design, in the shape of a small picture.
fn mountains(width: u32, height: u32) -> Small {
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    let (scale_x, scale_y) = (238.0 / width as f32, 150.0 / height as f32);
    let ridge = [
        (0.0, 150.0),
        (74.0, 64.0),
        (124.0, 114.0),
        (174.0, 76.0),
        (238.0, 150.0),
    ];
    for row in 0..height {
        for column in 0..width {
            let (x, y) = (column as f32 * scale_x, row as f32 * scale_y);
            let top = ridge.windows(2).find_map(|part| {
                let ((x0, y0), (x1, y1)) = (part[0], part[1]);
                (x0..=x1)
                    .contains(&x)
                    .then_some(y0 + (y1 - y0) * (x - x0) / (x1 - x0))
            });
            let is_sun = (x - 180.0).hypot(y - 44.0) < 20.0;
            let color = if top.is_some_and(|top| y > top) {
                [0x17, 0x26, 0x3b, 255]
            } else if is_sun {
                [0xff, 0xd9, 0xa0, 255]
            } else {
                [0x2c, 0x4a, 0x6e, 255]
            };
            pixels.extend(color);
        }
    }
    Small {
        picture: Handle::from_rgba(width, height, pixels),
        size: Size::new(width as f32, height as f32),
    }
}

/// What the engine finds of these cards a little later.
pub fn details(cards: &[Card]) -> Vec<(CardId, Detail)> {
    let detail = |card: &Card| match &card.face {
        Face::Picture { size: None, .. } => Some(Detail::Picture(None)),
        Face::Picture {
            size: Some((width, height)),
            ..
        } => {
            let small = (480.min(*width), 300.min(*height));
            Some(Detail::Picture(Some(mountains(small.0, small.1))))
        }
        Face::Files { count, first } => Some(Detail::Files {
            names: std::iter::once(first.clone())
                .chain((2..=*count).map(|number| format!("photo-{number:02}.jpg")))
                .collect(),
            lost: if *count == 12 { 2 } else { 0 },
        }),
        _ => None,
    };
    let found = cards
        .iter()
        .filter_map(|card| Some((card.id, detail(card)?)));
    found.collect()
}

/// What the engine reads of a card that is seen from close.
pub fn whole(card: &Card) -> Content {
    let text = match &card.face {
        Face::Picture { size: None, .. } => return Content::NoPicture,
        Face::Picture {
            size: Some((width, height)),
            ..
        } => {
            let small = mountains(*width, *height);
            let Handle::Rgba { pixels, .. } = small.picture else {
                unreachable!("made of pixels");
            };
            let pixels = RgbaImage::from_raw(*width, *height, pixels.to_vec()).unwrap();
            return Content::Picture(Whole::WithOpacity(Arc::new(pixels)));
        }
        Face::Files { count, first } => {
            let names = (2..=*count).map(|number| format!("photo-{number:02}.jpg"));
            let file = |(number, name): (usize, String)| Seen {
                name,
                folder: "~/Images/Voyages".into(),
                state: match number {
                    2 | 5 => State::Gone,
                    4 => State::Folder,
                    number => State::File(1_234_567 * number as u64 + 900),
                },
            };
            let names = std::iter::once(first.clone()).chain(names);
            return Content::Files(names.enumerate().map(file).collect());
        }
        Face::Text { cut: true, .. } => POEM.repeat(40),
        Face::Text { start, .. } => start.clone(),
        Face::Link { host, path } => format!("https://{host}/{path}?id=4&utm_source=lettre"),
        Face::Colour { text, .. } => text.clone(),
    };
    Content::Text {
        paper: Arc::new(Paper::new(&text)),
        first: 0,
        changes: Change::ALL
            .into_iter()
            .filter(|change| change.of(&text).is_some())
            .collect(),
        text: text.into(),
    }
}

/// The hand before anything was read.
pub fn opening(surface: Surface) -> App {
    let setup = Setup {
        // No task runs in these tests, so nothing looks there.
        places: Some(Places::new("/nowhere".into(), None)),
        surface,
        can_paste: surface == OVERLAY,
        by_shortcut: false,
        ending: SharedEnding::default(),
        started: None,
    };
    App {
        desktop: Desktop::HyprlandLua,
        program: "/home/ada/.local/share/Colony/apps/tachy".into(),
        ..App::new(Prefs::default(), setup)
    }
}

/// The hand with cards and a daemon that runs, over the screen.
pub fn app(cards: Vec<Card>) -> App {
    let status = Status {
        version: env!("CARGO_PKG_VERSION").into(),
        on_clipboard: cards.first().map(|card| card.id),
        ..Status::default()
    };
    let details = details(&cards);
    let messages = [
        Message::Read(Ok(Some(cards))),
        Message::Service(Ok(Service::Active)),
        Message::Heard(Ok(status)),
        Message::Detailed(details),
    ];
    with(opening(OVERLAY), messages)
}

/// Lets `app` do something, without the tasks that would touch the computer.
pub fn with(mut app: App, messages: impl IntoIterator<Item = Message>) -> App {
    for message in messages {
        let _ = app.update(message);
    }
    app
}
