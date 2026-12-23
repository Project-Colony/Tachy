//! What to read of a copy, decided from the names of its types alone.
//!
//! Only the types below are ever asked for. Asking for others breaks programs:
//! Firefox never ends its answer to `SAVE_TARGETS`.

use super::MARK;
use crate::engine::card::FORMATS;
use crate::engine::picture;

/// Set by password managers and by the private windows of browsers. Its content
/// does not matter: a copy that has it is not read at all.
const SECRET: &str = "x-kde-passwordManagerHint";
const GNOME_FILES: &str = "x-special/gnome-copied-files";
const FILES: &str = "text/uri-list";
const HTML: &str = FORMATS[0];
const RTF: &str = FORMATS[1];
const SUGGESTED_NAME: &str = "application/x-kde-suggestedfilename";
/// The address of a copied link, and its words.
const FIREFOX_LINK: &str = "text/x-moz-url";
/// The address of the page.
const FIREFOX_PAGE: &str = "text/x-moz-url-priv";
const CHROMIUM_PAGE: &str = "chromium/x-source-url";
/// Types asked for in one copy. A program answers each one, some of them slowly.
const MOST: usize = 5;
/// The first one that is offered is read. The last two are names of X11.
pub(super) const TEXTS: [&str; 5] = [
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
    Read(Box<Wanted>),
}

/// The types to ask for, spelled as the program offers them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Wanted {
    pub gnome_files: Option<String>,
    pub files: Option<String>,
    pub text: Option<String>,
    pub picture: Option<String>,
    pub picture_name: Option<String>,
    /// The formatting of the text. When a picture is there too, it also says which
    /// of the two was meant.
    pub html: Option<String>,
    pub rtf: Option<String>,
    pub firefox_page: Option<String>,
    pub chromium_page: Option<String>,
    pub link: Option<String>,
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
            return Self::Read(Box::new(Wanted {
                gnome_files: Some(gnome_files),
                ..Wanted::default()
            }));
        }
        let text = TEXTS.iter().find_map(|name| find(name));
        let picture = picture::TYPES.iter().find_map(|name| find(name));
        let files = find(FILES);
        let html = find(HTML).filter(|_| text.is_some() && (picture.is_some() || files.is_none()));
        let mut wanted = Wanted {
            files,
            picture_name: find(SUGGESTED_NAME).filter(|_| picture.is_some()),
            text,
            picture,
            html,
            ..Wanted::default()
        };
        let main = [&wanted.files, &wanted.text, &wanted.picture];
        if main.iter().all(|name| name.is_none()) {
            return Self::OtherKind;
        }
        // Files have no formatting and come from no page. For the rest, as many as
        // there is room for.
        let taken = main.into_iter().chain([&wanted.picture_name, &wanted.html]);
        let mut left = MOST - taken.flatten().count();
        if wanted.files.is_none() {
            for (place, name) in [
                (&mut wanted.firefox_page, FIREFOX_PAGE),
                (&mut wanted.chromium_page, CHROMIUM_PAGE),
                (&mut wanted.rtf, RTF),
                (&mut wanted.link, FIREFOX_LINK),
            ] {
                if left > 0 && (name != RTF || wanted.text.is_some()) {
                    *place = find(name);
                    left -= usize::from(place.is_some());
                }
            }
        }
        Self::Read(Box::new(wanted))
    }
}

/// Whether a picture seems to come from a tool without a window, a capture of the
/// screen most often: the window behind did not make it. Such a tool offers the
/// picture under one type, and a program with a window has several.
pub fn is_of_a_tool(types: &[String]) -> bool {
    let is = |name: &String, known: &str| name.eq_ignore_ascii_case(known);
    let mut pictures = 0;
    types.iter().all(|name| {
        let is_picture = picture::TYPES.iter().any(|known| is(name, known));
        pictures += usize::from(is_picture);
        is_picture || is(name, SUGGESTED_NAME)
    }) && pictures == 1
}

/// Browsers copy a picture together with a text, its address, and with HTML
/// that holds nothing but the picture. LibreOffice and others copy a text
/// together with a picture of it, and HTML with the text.
///
/// `is_cut` when the HTML goes on after what was read. The address of a picture
/// can be the picture itself, and very long.
pub fn is_only_a_picture(html: &str, is_cut: bool) -> bool {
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
        let tag = &rest[..end.unwrap_or(rest.len())];
        let name = tag.split([' ', '\t', '\r', '\n', '/']).next();
        if name.is_some_and(|name| name.eq_ignore_ascii_case("img")) {
            pictures += 1;
        }
        let Some(end) = end else {
            return is_cut && pictures == 1;
        };
        rest = &rest[end + 1..];
    }
    pictures == 1 && !is_cut && is_blank(rest)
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

/// A zero byte counts as nothing.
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
            wanted.firefox_page,
            wanted.chromium_page,
            wanted.rtf,
            wanted.link,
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
            ["text/html", "text/plain;charset=UTF-8"]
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
    fn the_page_is_asked_for_beside_the_copy_and_five_types_at_most() {
        assert_eq!(
            wanted(&[
                "text/plain",
                FIREFOX_LINK,
                "text/html",
                FIREFOX_PAGE,
                "text/_moz_htmlcontext"
            ]),
            ["text/html", "text/plain", FIREFOX_PAGE, FIREFOX_LINK]
        );
        assert_eq!(
            wanted(&[
                FIREFOX_LINK,
                FIREFOX_PAGE,
                "text/html",
                "text/plain",
                "image/png",
                SUGGESTED_NAME
            ]),
            [
                "text/html",
                "text/plain",
                "image/png",
                SUGGESTED_NAME,
                FIREFOX_PAGE
            ]
        );
        assert_eq!(
            wanted(&["text/uri-list", CHROMIUM_PAGE]),
            ["text/uri-list"],
            "files come from no page"
        );
        assert_eq!(choice(&[CHROMIUM_PAGE]), Choice::OtherKind);
    }

    #[test]
    fn the_formatting_is_asked_for_beside_a_text_only() {
        // LibreOffice Writer.
        assert_eq!(
            wanted(&["text/rtf", "text/html", "text/plain", "text/richtext"]),
            ["text/html", "text/plain", RTF]
        );
        assert_eq!(wanted(&[RTF, "image/png"]), ["image/png"]);
        assert_eq!(wanted(&[HTML, "image/png"]), ["image/png"]);
        assert_eq!(
            wanted(&[HTML, RTF, "text/uri-list", "text/plain"]),
            ["text/uri-list", "text/plain"]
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
    fn a_capture_of_the_screen_has_one_type() {
        let is_of_a_tool = |types: &[&str]| {
            let types: Vec<_> = types.iter().map(ToString::to_string).collect();
            super::is_of_a_tool(&types)
        };
        assert!(is_of_a_tool(&["image/png"]));
        assert!(is_of_a_tool(&["IMAGE/PNG", SUGGESTED_NAME]));
        for types in [
            &["image/png", "image/bmp"][..],
            &["image/png", "text/html"],
            &["image/png", "SAVE_TARGETS"],
            &["text/plain"],
            &[SUGGESTED_NAME],
            &[],
        ] {
            assert!(!is_of_a_tool(types), "{types:?}");
        }
    }

    #[test]
    fn html_tells_a_copied_picture_from_a_picture_of_a_text() {
        for html in [
            r#"<img src="https://example.org/a.png" alt="a > b">"#,
            "<meta http-equiv=\"content-type\" content=\"text/html\"><IMG src='a'/>",
            "<html><body>\n<!--StartFragment--><img src=a><!--EndFragment-->\n</body></html>",
        ] {
            assert!(is_only_a_picture(html, false), "{html}");
        }
        for html in [
            "",
            "<table><tr><td>12</td></tr></table>",
            "<p><img src=a> and a text</p>",
            "<img src=a><img src=b>",
            "<img src=a",
            "plain",
        ] {
            assert!(!is_only_a_picture(html, false), "{html}");
        }
        // Cut inside the address of the picture, then after it.
        assert!(is_only_a_picture(
            "<img src=\"data:image/png;base64,AAAA",
            true
        ));
        assert!(!is_only_a_picture("<img src=a><p>a te", true));
        assert!(!is_only_a_picture("<img src=a>", true));
    }
}
