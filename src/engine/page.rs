//! The page of a browser that a copy comes from. Firefox and the browsers built
//! on Chromium put its address beside the copy, under names of their own.

use serde::{Deserialize, Serialize};

/// No longer address is kept. The ones in use are much shorter.
const LONGEST_ADDRESS: usize = 4096;
/// In characters. A card shows less.
const LONGEST_TITLE: usize = 300;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Page {
    /// Of the page that was open.
    pub address: Option<String>,
    /// The words of a copied link.
    pub title: Option<String>,
}

impl Page {
    /// Whether there is nothing worth keeping.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Reads `text/x-moz-url-priv` of Firefox: the address, in UTF-16.
    pub fn of_firefox(bytes: &[u8]) -> Option<String> {
        web_address(&utf16(bytes))
    }

    /// Reads `chromium/x-source-url`: the address, in UTF-8.
    pub fn of_chromium(bytes: &[u8]) -> Option<String> {
        web_address(str::from_utf8(bytes).ok()?)
    }

    /// Reads `text/x-moz-url` of Firefox: the address of a link, then its words
    /// on the next line, in UTF-16.
    pub fn title_of_link(bytes: &[u8]) -> Option<String> {
        let text = utf16(bytes);
        let (address, title) = text.split_once('\n')?;
        let address = web_address(address)?;
        let title: String = title
            .lines()
            .next()?
            .chars()
            .filter(|sign| !sign.is_control())
            .take(LONGEST_TITLE)
            .collect();
        let title = title.trim();
        (!title.is_empty() && title != address).then(|| title.to_string())
    }
}

/// Only an address that a browser can open again. `file:`, `about:` and
/// `javascript:` say nothing of a page, or are dangerous to open.
pub fn web_address(text: &str) -> Option<String> {
    let address = text.trim_matches(|sign: char| sign.is_whitespace() || sign == '\0');
    let (scheme, rest) = address.split_once("://")?;
    let is_web = ["http", "https"]
        .iter()
        .any(|known| scheme.eq_ignore_ascii_case(known));
    let is_clean = !address
        .chars()
        .any(|sign| sign.is_whitespace() || sign.is_control());
    (is_web && is_clean && !rest.is_empty() && address.len() <= LONGEST_ADDRESS)
        .then(|| address.to_string())
}

/// What is not UTF-16 becomes the sign of a broken character.
fn utf16(bytes: &[u8]) -> String {
    let units = bytes.as_chunks().0.iter().copied().map(u16::from_ne_bytes);
    char::decode_utf16(units)
        .map(|letter| letter.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn in_utf16(text: &str) -> Vec<u8> {
        text.encode_utf16().flat_map(u16::to_ne_bytes).collect()
    }

    #[test]
    fn the_page_is_read_as_each_browser_writes_it() {
        let address = "https://example.org/café?a=1#b";
        let written = in_utf16(address);
        assert_eq!(Page::of_firefox(&written).as_deref(), Some(address));
        let ended = format!("{address}\0");
        let found = Page::of_chromium(ended.as_bytes());
        assert_eq!(found.as_deref(), Some(address));

        let link = in_utf16("https://example.org/\nUn café 🦊\u{7}\r\nmore");
        let title = Page::title_of_link(&link);
        assert_eq!(title.as_deref(), Some("Un café 🦊"));
    }

    #[test]
    fn only_an_address_of_the_web_is_kept() {
        for hostile in [
            "javascript:alert(1)",
            "javascript://example.org/%0aalert(1)",
            "file:///etc/passwd",
            "about:blank",
            "https://",
            "https://a b",
            "https://a\nhttps://b",
            "",
        ] {
            assert_eq!(Page::of_chromium(hostile.as_bytes()), None, "{hostile}");
            assert_eq!(Page::of_firefox(&in_utf16(hostile)), None, "{hostile}");
        }
        let long = format!("https://{}", "a".repeat(LONGEST_ADDRESS));
        assert_eq!(Page::of_chromium(long.as_bytes()), None);
        assert_eq!(Page::of_chromium(b"https://\xff"), None);
    }

    #[test]
    fn broken_utf16_is_no_accident() {
        assert_eq!(Page::of_firefox(&[0x68]), None);
        // Half of a pair, and an odd length.
        let mut broken = in_utf16("https://a/");
        broken.extend(0xd800_u16.to_ne_bytes());
        broken.push(1);
        let found = Page::of_firefox(&broken);
        assert_eq!(found.as_deref(), Some("https://a/\u{fffd}"));
        assert_eq!(Page::title_of_link(&in_utf16("https://a/")), None);
        assert_eq!(
            Page::title_of_link(&in_utf16("https://a/\nhttps://a/")),
            None
        );
        assert_eq!(Page::title_of_link(&in_utf16("file:///a\nA")), None);
    }
}
