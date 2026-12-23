//! What to read of a copy, decided from the names of its types alone.
//!
//! Only the types below are ever asked for. Asking for others breaks programs:
//! Firefox never ends its answer to `SAVE_TARGETS`.

use super::MARK;
use crate::engine::picture;

/// Set by password managers and by the private windows of browsers. Its content
/// does not matter: a copy that has it is not read at all.
const SECRET: &str = "x-kde-passwordManagerHint";
const GNOME_FILES: &str = "x-special/gnome-copied-files";
const FILES: &str = "text/uri-list";
const HTML: &str = "text/html";
const SUGGESTED_NAME: &str = "application/x-kde-suggestedfilename";
/// The first one that is offered is read. The last two are names of X11.
const TEXTS: [&str; 5] = [
    "text/plain;charset=utf-8",
    "UTF8_STRING",
    "text/plain",
    "TEXT",
    "STRING",
];

#[derive(Debug, PartialEq, Eq)]
pub enum Choice {
    /// Offered by Tachy itself, with the number of the offer.
    Own(u64),
    Secret,
    OtherKind,
    Read(Wanted),
}

/// The types to ask for, spelled as the program offers them.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Wanted {
    pub gnome_files: Option<String>,
    pub files: Option<String>,
    pub text: Option<String>,
    pub picture: Option<String>,
    pub picture_name: Option<String>,
    /// A text and a picture are both there, and this says which one was meant.
    pub html: Option<String>,
}

impl Choice {
    pub fn of(types: &[String]) -> Self {
        let find = |name: &str| {
            types
                .iter()
                .find(|known| known.eq_ignore_ascii_case(name))
                .cloned()
        };
        if find(SECRET).is_some() {
            return Self::Secret;
        }
        if let Some(number) = types.iter().find_map(|name| name.strip_prefix(MARK)) {
            // Copied from an offer of Tachy by another program, it is odd at
            // worst.
            return Self::Own(number.parse().unwrap_or(0));
        }

        if let Some(gnome_files) = find(GNOME_FILES) {
            return Self::Read(Wanted {
                gnome_files: Some(gnome_files),
                ..Wanted::default()
            });
        }
        let text = TEXTS.iter().find_map(|name| find(name));
        let picture = picture::TYPES.iter().find_map(|name| find(name));
        let html = find(HTML).filter(|_| text.is_some() && picture.is_some());
        let wanted = Wanted {
            files: find(FILES),
            picture_name: find(SUGGESTED_NAME).filter(|_| picture.is_some()),
            gnome_files: None,
            text,
            picture,
            html,
        };
        if wanted == Wanted::default() {
            Self::OtherKind
        } else {
            Self::Read(wanted)
        }
    }
}

/// Browsers copy a picture together with a text, its address, and with HTML
/// that holds nothing but the picture. LibreOffice and others copy a text
/// together with a picture of it, and HTML with the text.
pub fn is_only_a_picture(html: &str) -> bool {
    let mut pictures = 0;
    let mut rest = html;
    while let Some(open) = rest.find('<') {
        if !is_blank(&rest[..open]) {
            return false;
        }
        rest = &rest[open + 1..];
        let end = if rest.starts_with("!--") {
            rest.find("-->").map(|end| end + 2)
        } else {
            end_of_tag(rest)
        };
        let Some(end) = end else {
            return false;
        };
        let name = rest[..end].split([' ', '\t', '\r', '\n', '/']).next();
        if name.is_some_and(|name| name.eq_ignore_ascii_case("img")) {
            pictures += 1;
        }
        rest = &rest[end + 1..];
    }
    pictures == 1 && is_blank(rest)
}

/// The first ">" that is not inside quotes.
fn end_of_tag(tag: &str) -> Option<usize> {
    let mut quote = None;
    tag.char_indices().find_map(|(index, sign)| {
        match (quote, sign) {
            (None, '>') => return Some(index),
            (None, '"' | '\'') => quote = Some(sign),
            (Some(open), _) if open == sign => quote = None,
            _ => {}
        }
        None
    })
}

/// Some programs clear the clipboard by copying one zero byte.
pub fn is_blank(text: &str) -> bool {
    text.chars()
        .all(|sign| sign.is_whitespace() || sign == '\0' || sign == '\u{feff}')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choice(types: &[&str]) -> Choice {
        let types: Vec<_> = types.iter().map(ToString::to_string).collect();
        Choice::of(&types)
    }

    fn wanted(types: &[&str]) -> Vec<String> {
        let Choice::Read(wanted) = choice(types) else {
            panic!("nothing to read in {types:?}");
        };
        [
            wanted.gnome_files,
            wanted.files,
            wanted.html,
            wanted.text,
            wanted.picture,
            wanted.picture_name,
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    #[test]
    fn a_secret_is_seen_wherever_the_mark_is() {
        for types in [
            &[SECRET][..],
            &["text/plain", SECRET],
            &[SECRET, "text/plain", "image/png"],
            &["text/plain", "X-KDE-PasswordManagerHint"],
            &[GNOME_FILES, SECRET],
            &["application/x-tachy-offer;number=4", SECRET],
        ] {
            assert_eq!(choice(types), Choice::Secret, "{types:?}");
        }
    }

    #[test]
    fn only_known_types_are_asked_for() {
        assert_eq!(
            wanted(&[
                "SAVE_TARGETS",
                "TIMESTAMP",
                "text/_moz_htmlinfo",
                "text/html",
                "UTF8_STRING",
                "text/plain;charset=UTF-8",
                "text/plain"
            ]),
            ["text/plain;charset=UTF-8"]
        );
        assert_eq!(choice(&["SAVE_TARGETS", "TARGETS"]), Choice::OtherKind);
        assert_eq!(choice(&["text/html"]), Choice::OtherKind);
        assert_eq!(choice(&[]), Choice::OtherKind);
        assert_eq!(
            choice(&["application/x-tachy-offer;number=12", "text/plain"]),
            Choice::Own(12)
        );
    }

    #[test]
    fn files_come_first_and_one_picture_is_enough() {
        assert_eq!(
            wanted(&["text/plain", "text/uri-list", GNOME_FILES, "image/png"]),
            [GNOME_FILES]
        );
        assert_eq!(
            wanted(&["text/uri-list", "text/plain"]),
            ["text/uri-list", "text/plain"]
        );
        assert_eq!(
            wanted(&["image/jpeg", "image/png", "image/bmp", SUGGESTED_NAME]),
            ["image/png", SUGGESTED_NAME]
        );
        assert_eq!(
            wanted(&["text/html", "text/plain", "image/png"]),
            ["text/html", "text/plain", "image/png"]
        );
    }

    #[test]
    fn html_tells_a_copied_picture_from_a_picture_of_a_text() {
        for html in [
            r#"<img src="https://example.org/a.png" alt="a > b">"#,
            "<meta http-equiv=\"content-type\" content=\"text/html\"><IMG src='a'/>",
            "<html><body>\n<!--StartFragment--><img src=a><!--EndFragment-->\n</body></html>",
        ] {
            assert!(is_only_a_picture(html), "{html}");
        }
        for html in [
            "",
            "<table><tr><td>12</td></tr></table>",
            "<p><img src=a> and a text</p>",
            "<img src=a><img src=b>",
            "<img src=a",
            "plain",
        ] {
            assert!(!is_only_a_picture(html), "{html}");
        }
    }
}
