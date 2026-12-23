//! A card: one copy, and what its face shows.

use super::files::FileList;
use super::page::Page;
use super::recognise;
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

/// The type under which a text is kept.
pub const TEXT: &str = "text/plain;charset=utf-8";
/// The type under which a list of files is kept.
pub const FILES: &str = "text/uri-list";

/// Never used twice, even after its card is gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct CardId(pub(super) i64);

impl CardId {
    pub fn number(self) -> i64 {
        self.0
    }
}

/// As [`CardId::number`] writes it.
impl std::str::FromStr for CardId {
    type Err = std::num::ParseIntError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        text.parse().map(Self)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub id: CardId,
    /// When it was copied, or taken again, for the last time. In seconds since
    /// 1970.
    pub copied_at: i64,
    pub pinned: bool,
    /// The room it takes on the disk.
    pub bytes: u64,
    /// The program that had the keyboard at that time. Wayland does not say who
    /// copied, so this is a good guess and not a proof.
    pub source: Option<Source>,
    /// The page of a browser that it comes from.
    pub page: Option<Page>,
    pub face: Face,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    /// The name that the desktop shows for the program.
    pub name: String,
    /// What the desktop calls its windows: `com.mitchellh.ghostty`.
    pub class: String,
}

/// What a card shows without reading its content.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Face {
    Text {
        /// The start of the text, without the empty lines before it.
        start: String,
        /// Of the whole text.
        lines: usize,
        /// `start` is not all of it.
        cut: bool,
    },
    Link {
        host: String,
        /// Readable, without the slashes at its ends. Can be empty.
        path: String,
    },
    Colour {
        /// As it was copied.
        text: String,
        /// Red, green, blue and opacity.
        rgba: [u8; 4],
    },
    Picture {
        /// Few programs give one.
        name: Option<String>,
        /// Width and height, unless the picture is damaged.
        size: Option<(u32, u32)>,
    },
    Files {
        count: usize,
        /// The name of the first one.
        first: String,
    },
}

/// The whole content of a card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Content {
    /// Byte for byte as it was copied, so not always valid UTF-8.
    Text(Vec<u8>),
    Picture {
        mime_type: String,
        bytes: Vec<u8>,
    },
    Files(FileList),
}

impl Content {
    /// The type and the bytes that go to the disk. Two copies are the same card
    /// when both are equal.
    pub(super) fn stored(&self) -> (&str, Cow<'_, [u8]>) {
        match self {
            Self::Text(text) => (TEXT, text.into()),
            Self::Picture { mime_type, bytes } => (mime_type, bytes.into()),
            Self::Files(files) => (FILES, files.to_uri_list().into_bytes().into()),
        }
    }

    pub(super) fn from_stored(mime_type: String, bytes: Vec<u8>) -> Self {
        match mime_type.as_str() {
            TEXT => Self::Text(bytes),
            FILES => Self::Files(FileList::from_uri_list(&bytes)),
            _ => Self::Picture { mime_type, bytes },
        }
    }
}

/// A copy on its way to the history.
#[derive(Debug, Clone)]
pub struct Draft {
    pub content: Content,
    pub face: Face,
    /// A small picture, as a PNG or JPEG file.
    pub thumbnail: Option<Vec<u8>>,
    pub source: Option<Source>,
    pub page: Option<Page>,
}

impl Draft {
    pub fn of_text(text: Vec<u8>) -> Self {
        let face = recognise::text(&String::from_utf8_lossy(&text));
        Self {
            content: Content::Text(text),
            face,
            thumbnail: None,
            source: None,
            page: None,
        }
    }

    pub fn of_files(files: FileList) -> Self {
        let face = Face::Files {
            count: files.len(),
            first: files.names().next().unwrap_or_default(),
        };
        Self {
            content: Content::Files(files),
            face,
            thumbnail: None,
            source: None,
            page: None,
        }
    }

    pub fn of_picture(mime_type: String, bytes: Vec<u8>, name: Option<String>) -> Self {
        let look = super::picture::look(&bytes);
        Self {
            content: Content::Picture { mime_type, bytes },
            face: Face::Picture {
                name,
                size: look.size,
            },
            thumbnail: look.thumbnail,
            source: None,
            page: None,
        }
    }
}
