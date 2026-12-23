//! Puts a card on the clipboard. The daemon then holds the copy, as the program
//! that made it did, until something else is copied.

use super::source::{self, Asked};
use super::{MARK, choice::TEXTS};
use crate::engine::card::{Content, FILES, Format, TEXT};
use crate::engine::picture;
use std::error::Error;
use wl_clipboard_rs::copy::{self, MimeType, Options, Source};

/// What a program can ask for, by type.
#[derive(Debug)]
pub struct Prepared(Vec<(String, Vec<u8>)>);

/// Makes every type that `content` is offered under. A large picture takes a
/// second or two. The `formats` come after the text.
pub fn prepare(content: Content, formats: Vec<Format>) -> Prepared {
    let mut types = types(content);
    types.extend(formats);
    Prepared(types)
}

/// Offers a content. The desktop has it once the watch reports the offer of this
/// `number`: Wayland itself never says so. `asked` tells who reads it.
pub fn offer(
    Prepared(mut types): Prepared,
    number: u64,
    asked: &Asked,
) -> Result<(), Box<dyn Error>> {
    types.push((format!("{MARK}{number}"), Vec::new()));
    source::offer(types, asked)
}

/// Offers a text that is no card, and returns once something else is copied.
pub fn hold(text: String) -> Result<(), copy::Error> {
    Options::new().foreground(true).clone().copy(
        Source::Bytes(text.into_bytes().into()),
        MimeType::Specific(TEXT.to_string()),
    )
}

/// Empties the clipboard, for a card that has to be forgotten.
pub fn clear() -> Result<(), copy::Error> {
    copy::clear(copy::ClipboardType::Regular, copy::Seat::All)
}

/// A text goes under each of the names that programs know it by.
fn types(content: Content) -> Vec<(String, Vec<u8>)> {
    let text = |text: Vec<u8>| TEXTS.map(|name| (name.to_string(), text.clone()));
    match content {
        Content::Text(words) => text(words).into(),
        Content::Files(files) => {
            let mut types = Vec::from(text(files.to_text()));
            types.push((FILES.to_string(), files.to_uri_list().into_bytes()));
            let gnome = "x-special/gnome-copied-files";
            types.push((gnome.to_string(), files.to_gnome().into_bytes()));
            types
        }
        Content::Picture { mime_type, bytes } => {
            let png = (mime_type != picture::PNG)
                .then(|| picture::to_png(&bytes))
                .flatten()
                .map(|png| (picture::PNG.to_string(), png));
            [(mime_type, bytes)].into_iter().chain(png).collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::files::FileList;
    use crate::engine::picture::tests::png;

    fn names(content: Content) -> Vec<String> {
        types(content).into_iter().map(|(name, _)| name).collect()
    }

    #[test]
    fn a_picture_that_is_not_a_png_is_offered_as_one_too() {
        let mut bmp = std::io::Cursor::new(Vec::new());
        image::load_from_memory(&png(3, 3, [1, 2, 3, 255]))
            .unwrap()
            .write_to(&mut bmp, image::ImageFormat::Bmp)
            .unwrap();
        let picture = |mime_type: &str, bytes| Content::Picture {
            mime_type: mime_type.to_string(),
            bytes,
        };
        assert_eq!(
            names(picture("image/bmp", bmp.into_inner())),
            ["image/bmp", "image/png"]
        );
        assert_eq!(names(picture("image/png", Vec::new())), ["image/png"]);
        assert_eq!(names(picture("image/webp", vec![1])), ["image/webp"]);
    }

    #[test]
    fn the_paths_come_before_the_addresses() {
        let files = FileList::from_gnome(b"cut\nfile:///home/ada/a%20b");
        let types = types(Content::Files(files));
        let types: Vec<_> = types
            .iter()
            .map(|(name, bytes)| (name.as_str(), str::from_utf8(bytes).unwrap()))
            .collect();
        assert_eq!(
            types,
            [
                ("text/plain;charset=utf-8", "/home/ada/a b"),
                ("UTF8_STRING", "/home/ada/a b"),
                ("text/plain", "/home/ada/a b"),
                ("TEXT", "/home/ada/a b"),
                ("STRING", "/home/ada/a b"),
                ("text/uri-list", "file:///home/ada/a%20b\r\n"),
                (
                    "x-special/gnome-copied-files",
                    "copy\nfile:///home/ada/a%20b"
                ),
            ]
        );
    }
}
