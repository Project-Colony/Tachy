//! What a copied text is: a link, a colour, or a text.

use super::card::Face;
use super::files::decoded;
use super::notation;
use std::borrow::Cow;

/// Longer than any address or colour that someone would copy.
const LONGEST: usize = 4096;
/// What a card shows of a text, in bytes.
const START: usize = 2048;

pub fn text(text: &str) -> Face {
    let text = &*with_plain_ends(text);
    let word = text.trim();
    if word.len() <= LONGEST && !word.contains('\n') {
        if let Some(link) = link(word) {
            return link;
        }
        if let Some(rgba) = colour(word) {
            return Face::Colour {
                text: word.to_string(),
                rgba,
            };
        }
    }

    // The empty lines before the text go, and not the spaces of its first line.
    let first = text.len() - text.trim_start().len();
    let from = text[..first].rfind('\n').map_or(0, |end| end + 1);
    let shown = text[from..].trim_end();
    let start = &shown[..shown.floor_char_boundary(START)];
    Face::Text {
        start: start.chars().filter(|sign| is_shown(*sign)).collect(),
        lines: text.trim_end().lines().count(),
        cut: start.len() < shown.len(),
    }
}

/// Whether a line ends there. The progress of a program is written with "\r" alone,
/// and some editors have signs of their own.
pub fn is_line_end(sign: char) -> bool {
    matches!(
        sign,
        '\n' | '\r' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}'
    )
}

/// The text with "\n" at the end of each line, to be shown.
pub fn with_plain_ends(text: &str) -> Cow<'_, str> {
    if text.contains(|sign| sign != '\n' && is_line_end(sign)) {
        text.replace("\r\n", "\n").replace(is_line_end, "\n").into()
    } else {
        text.into()
    }
}

/// A character of control has no picture, or changes the order of the others.
pub fn is_shown(sign: char) -> bool {
    matches!(sign, '\n' | '\t')
        || !(sign.is_control()
            || matches!(sign, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}'))
}

fn link(word: &str) -> Option<Face> {
    let (scheme, rest) = word.split_once("://")?;
    let is_web = ["http", "https"]
        .iter()
        .any(|known| scheme.eq_ignore_ascii_case(known));
    if !is_web || word.contains(char::is_whitespace) || !word.chars().all(is_shown) {
        return None;
    }
    let (host, path) = rest.split_at(rest.find(['/', '?', '#']).unwrap_or(rest.len()));
    // What comes before "@" can be a password, and is never the site.
    let host = host.rsplit('@').next().unwrap_or(host);
    let is_host =
        |sign: char| sign.is_alphanumeric() || matches!(sign, '.' | '-' | '_' | ':' | '[' | ']');
    if !host.chars().any(char::is_alphanumeric) || !host.chars().all(is_host) {
        return None;
    }

    let path = &path[..path.find(['?', '#']).unwrap_or(path.len())];
    let path = path.trim_matches('/');
    let readable = String::from_utf8(decoded(path)).ok().filter(|path| {
        path.chars()
            .all(|sign| is_shown(sign) && !sign.is_control())
    });
    Some(Face::Link {
        host: host.to_lowercase(),
        path: readable.unwrap_or_else(|| path.to_string()),
    })
}

/// A colour as CSS or iced writes it. The name of a colour is a word like any other,
/// and so are digits without the "#".
fn colour(word: &str) -> Option<[u8; 4]> {
    if let Some(digits) = word.strip_prefix('#') {
        // "#120" is the number of a bug more often than a colour, "#333" is not.
        let is_number = digits.len() < 6
            && digits.bytes().all(|digit| digit.is_ascii_digit())
            && digits.bytes().any(|digit| digit != digits.as_bytes()[0]);
        if is_number {
            return None;
        }
    } else if !(word.contains('(') && word.ends_with(')')) {
        return None;
    }
    let css = csscolorparser::parse(word).map(|colour| colour.to_rgba8());
    css.ok().or_else(|| notation::from_iced(word))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn link_of(text: &str) -> Option<(String, String)> {
        match super::text(text) {
            Face::Link { host, path } => Some((host, path)),
            _ => None,
        }
    }

    fn colour_of(text: &str) -> Option<[u8; 4]> {
        match super::text(text) {
            Face::Colour { rgba, .. } => Some(rgba),
            _ => None,
        }
    }

    #[test]
    fn a_line_ends_in_every_way() {
        let shown = |content| match text(content) {
            Face::Text { start, lines, .. } => (start, lines),
            face => panic!("{face:?}"),
        };
        let progress = "10 %\r50 %\rdone\r\n";
        assert_eq!(shown(progress), ("10 %\n50 %\ndone".to_string(), 3));
        assert_eq!(shown("a\u{2028}b\u{85}c"), ("a\nb\nc".to_string(), 3));
        assert_eq!(shown("a\r\n\r\nb"), ("a\n\nb".to_string(), 3));
    }

    #[test]
    fn a_link_shows_its_site_and_its_page() {
        let link = |text| link_of(text).map(|(host, path)| format!("{host} | {path}"));
        assert_eq!(
            link("https://github.com/Project-Colony").as_deref(),
            Some("github.com | Project-Colony")
        );
        assert_eq!(
            link(" HTTP://Localhost:3000/caf%C3%A9/?q=1#top \n").as_deref(),
            Some("localhost:3000 | café")
        );
        assert_eq!(
            link("https://example.org").as_deref(),
            Some("example.org | ")
        );
        for text in [
            "https://",
            "https:///etc",
            "ftp://example.org",
            "javascript://example.org/%0aalert(1)",
            "see https://example.org",
            "https://example.org and more",
            "https://example.org\nhttps://example.com",
            "https://exa\"mple.org",
        ] {
            assert_eq!(link(text), None, "{text}");
        }
    }

    #[test]
    fn a_link_shows_no_password_and_no_trick() {
        assert_eq!(
            link_of("https://ada:secret@example.org/a").unwrap().0,
            "example.org"
        );
        assert_eq!(
            link_of("https://github.com@example.org/").unwrap().0,
            "example.org"
        );
        // Reads backwards: the page keeps its signs.
        assert_eq!(
            link_of("https://example.org/%E2%80%AEgpj.exe").unwrap().1,
            "%E2%80%AEgpj.exe"
        );
    }

    #[test]
    fn colours_are_told_from_words_and_numbers() {
        assert_eq!(colour_of("#ff7c1e"), Some([255, 124, 30, 255]));
        assert_eq!(colour_of(" #FFF\n"), Some([255, 255, 255, 255]));
        assert_eq!(colour_of("#333"), Some([51, 51, 51, 255]));
        assert_eq!(colour_of("#123456"), Some([18, 52, 86, 255]));
        assert_eq!(colour_of("rgb(255, 124, 30)"), Some([255, 124, 30, 255]));
        assert_eq!(colour_of("hsl(0 100% 50% / 50%)"), Some([255, 0, 0, 128]));
        for text in [
            "ff7c1e", "123456", "#120", "#1234", "red", "tomato", "#ff7c1", "#zzz", "#",
            "print(1)", "rgb(", "()", "",
        ] {
            assert_eq!(colour_of(text), None, "{text}");
        }
    }

    #[test]
    fn a_text_keeps_the_spaces_of_its_first_line() {
        assert_eq!(
            super::text("\n  \n    fn main() {\r\n\t}\n\n"),
            Face::Text {
                start: "    fn main() {\n\t}".to_string(),
                lines: 4,
                cut: false
            }
        );
    }

    #[test]
    fn a_long_text_is_cut_between_two_characters() {
        let Face::Text { start, lines, cut } = super::text(&"é".repeat(5000)) else {
            panic!("not a text");
        };
        assert!(cut);
        assert_eq!((start.chars().count(), lines), (START / 2, 1));
    }

    #[test]
    fn signs_without_a_picture_are_not_shown() {
        let Face::Text { start, .. } = super::text("a\0b\u{1b}[31mc\u{202e}d") else {
            panic!("not a text");
        };
        assert_eq!(start, "ab[31mcd");
    }
}
