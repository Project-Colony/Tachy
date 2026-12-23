//! Small changes to a text. Each one makes a new card, and the first one stays.

use super::card::Face;
use super::recognise;

/// A text longer than this, in bytes, is shown and never changed.
pub const LARGEST: usize = 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    OneLine,
    Trimmed,
    /// A link without the parameters that follow its reader around.
    Untracked,
    /// One word for the shell, whatever it holds.
    Quoted,
}

impl Change {
    pub const ALL: [Self; 4] = [Self::OneLine, Self::Trimmed, Self::Untracked, Self::Quoted];

    /// `None` when it would change nothing, or leave nothing.
    pub fn of(self, text: &str) -> Option<String> {
        if text.len() > LARGEST {
            return None;
        }
        let changed = match self {
            Self::OneLine => one_line(text)?,
            Self::Trimmed => text.trim().to_string(),
            Self::Untracked => untracked(text)?,
            Self::Quoted => quoted(text),
        };
        (changed != text && !changed.is_empty()).then_some(changed)
    }
}

/// The ends of the lines become one space, and the spaces inside a line stay.
/// `None` for a text that has one line already.
fn one_line(text: &str) -> Option<String> {
    if !text.trim().contains(recognise::is_line_end) {
        return None;
    }
    let lines = text.split(recognise::is_line_end).map(str::trim);
    let lines: Vec<&str> = lines.filter(|line| !line.is_empty()).collect();
    Some(lines.join(" "))
}

/// Parameters that only say where a reader comes from, on any site.
const TRACKERS: [&str; 33] = [
    "__hsfp",
    "__hssc",
    "__hstc",
    "__s",
    "_hsenc",
    "_hsmi",
    "_openstat",
    "dclid",
    "fbclid",
    "gad_source",
    "gbraid",
    "gclid",
    "gclsrc",
    "hsctatracking",
    "igsh",
    "igshid",
    "li_fat_id",
    "mc_cid",
    "mc_eid",
    "mkt_tok",
    "ml_subscriber",
    "ml_subscriber_hash",
    "msclkid",
    "oly_anon_id",
    "oly_enc_id",
    "rb_clickid",
    "s_cid",
    "srsltid",
    "ttclid",
    "twclid",
    "vero_id",
    "wbraid",
    "yclid",
];

/// The same, which mean something else on other sites.
const TRACKERS_OF_SITES: [(&str, &[&str]); 7] = [
    ("youtube.com", &["si", "feature", "pp"]),
    ("youtu.be", &["si", "feature"]),
    ("spotify.com", &["si"]),
    ("twitter.com", &["s", "t", "ref_src", "ref_url"]),
    ("x.com", &["s", "t", "ref_src", "ref_url"]),
    ("reddit.com", &["share_id", "rdt"]),
    (
        "tiktok.com",
        &["_r", "_t", "is_from_webapp", "sender_device"],
    ),
];

/// `None` for what is no link, and for one that nothing follows. Everything that stays is as it was, letter for
/// letter.
fn untracked(text: &str) -> Option<String> {
    let link = text.trim();
    let Face::Link { host, .. } = recognise::text(link) else {
        return None;
    };
    let is_on = |site: &str| {
        host.strip_suffix(site)
            .is_some_and(|rest| rest.is_empty() || rest.ends_with('.'))
    };
    let of_site: Vec<&str> = TRACKERS_OF_SITES
        .iter()
        .filter(|(site, _)| is_on(site))
        .flat_map(|(_, names)| names.iter().copied())
        .collect();
    let is_tracker = |parameter: &&str| {
        let name = parameter.split('=').next().unwrap_or_default();
        let name = name.to_ascii_lowercase();
        name.starts_with("utm_") || TRACKERS.contains(&&*name) || of_site.contains(&&*name)
    };

    let (link, anchor) = link.split_at(link.find('#').unwrap_or(link.len()));
    let (page, parameters) = link.split_once('?')?;
    let (trackers, kept): (Vec<&str>, Vec<&str>) = parameters.split('&').partition(is_tracker);
    if trackers.is_empty() {
        return None;
    }
    let mark = if kept.is_empty() { "" } else { "?" };
    Some(format!("{page}{mark}{}{anchor}", kept.join("&")))
}

/// Between single quotes the shell reads every sign as it is, but a quote.
fn quoted(text: &str) -> String {
    let is_plain = |sign: char| sign.is_ascii_alphanumeric() || "_-./:,@%+".contains(sign);
    if !text.is_empty() && text.chars().all(is_plain) {
        return text.to_string();
    }
    // No word of the shell can hold a zero byte.
    format!("'{}'", text.replace('\0', "").replace('\'', r"'\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_becomes_one_line() {
        let one_line = |text| Change::OneLine.of(text);
        assert_eq!(
            one_line("first\r\n   second  part \n\n\tthird\n").as_deref(),
            Some("first second  part third")
        );
        assert_eq!(one_line("a line  as it is"), None);
        assert_eq!(one_line(" \n "), None, "nothing would be left");
        assert_eq!(one_line("  one line \n"), None, "that is the other change");
        for text in ["a\rb", "a\n\rb", "a \u{2028}b", "a\u{85}b", "a\r\r\nb\r"] {
            assert_eq!(one_line(text).as_deref(), Some("a b"), "{text:?}");
        }
        assert_eq!(Change::Trimmed.of("\n\t a b \n").as_deref(), Some("a b"));
        assert_eq!(Change::Trimmed.of("a b"), None);
    }

    #[test]
    fn a_link_loses_what_follows_its_reader_and_nothing_else() {
        let untracked = |link| Change::Untracked.of(link);
        for (link, expected) in [
            (
                "https://example.org/a?utm_source=x&id=4&UTM_Medium=y&fbclid=z#part",
                "https://example.org/a?id=4#part",
            ),
            (
                "https://example.org/?gclid=1#:~:text=a%20b",
                "https://example.org/#:~:text=a%20b",
            ),
            (
                "https://youtu.be/abc?si=xyz&t=42",
                "https://youtu.be/abc?t=42",
            ),
            (
                "https://x.com/a/status/1?s=20&t=ab",
                "https://x.com/a/status/1",
            ),
            (
                "https://open.spotify.com/track/1?si=2",
                "https://open.spotify.com/track/1",
            ),
            (
                " https://example.org/?q=a+b%20c&&utm_id=1\n",
                "https://example.org/?q=a+b%20c&",
            ),
        ] {
            assert_eq!(untracked(link).as_deref(), Some(expected), "{link}");
        }
        for link in [
            "https://example.org/a?id=4&s=20&t=3&si=1",
            "https://example.org/?a=b\n",
            " https://example.org/?",
            "https://notyoutube.com/?si=1",
            "https://example.org/a#?utm_source=x",
            "https://example.org/",
            "see https://example.org/?utm_source=x",
            "utm_source=x",
        ] {
            assert_eq!(untracked(link), None, "{link}");
        }
    }

    #[test]
    fn a_text_that_is_too_long_is_left_alone() {
        let text = format!(" {}", "a".repeat(LARGEST));
        assert!(Change::ALL.iter().all(|change| change.of(&text).is_none()));
        assert!(Change::Trimmed.of(&text[..LARGEST]).is_some());
    }

    /// What the shell makes of it is the only judge.
    #[cfg(unix)]
    #[test]
    fn the_shell_reads_a_quoted_text_back() {
        for text in [
            "plain",
            "two words",
            "it's \"$HOME\" `id` $(id) \\ \\' !! ~ *",
            "a\nb\n\n",
            "-n",
            "'",
            "''",
            "#not a comment; rm x & | > <",
            "été 🦊",
            "=ls",
            "{a,b}[c]?",
        ] {
            let word = Change::Quoted.of(text).unwrap_or(text.to_string());
            let shell = std::process::Command::new("sh")
                .args(["-c", &format!("printf '%s|' {word}")])
                .output()
                .unwrap();
            let read = String::from_utf8(shell.stdout).unwrap();
            assert_eq!(read, format!("{text}|"), "{word}");
        }
        assert_eq!(Change::Quoted.of("cargo-1.2"), None);
        assert_eq!(Change::Quoted.of("a\0b").as_deref(), Some("'ab'"));
    }
}
