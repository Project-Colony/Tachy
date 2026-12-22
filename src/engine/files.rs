//! Copied files: a list of addresses, `file:///home/ada/a%20b.png`.

use std::path::PathBuf;

/// The addresses as they were copied, whose percent signs keep any file name
/// intact, even one that is not valid UTF-8.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FileList(Vec<String>);

impl FileList {
    /// Reads `text/uri-list`: one address on each line, `#` for a comment.
    pub fn from_uri_list(bytes: &[u8]) -> Self {
        Self(addresses(&String::from_utf8_lossy(bytes)))
    }

    /// Reads `x-special/gnome-copied-files`: "copy" or "cut", then the same.
    /// Which of the two it was is lost on purpose: a card can be used more than
    /// once, and a cut would move the files.
    pub fn from_gnome(bytes: &[u8]) -> Self {
        let text = String::from_utf8_lossy(bytes);
        let list = text.split_once('\n').map_or("", |(_, list)| list);
        Self(addresses(list))
    }

    /// Browsers offer the address of a link as a list too.
    pub fn has_files(&self) -> bool {
        self.0.iter().any(|address| {
            address
                .get(..5)
                .is_some_and(|scheme| scheme.eq_ignore_ascii_case("file:"))
        })
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// What a file manager shows: the last part of each address.
    pub fn names(&self) -> impl Iterator<Item = String> {
        self.0.iter().map(|address| {
            let name = address.trim_end_matches('/').rsplit('/').next();
            String::from_utf8_lossy(&decoded(name.unwrap_or(address))).into_owned()
        })
    }

    /// Where they are on this computer. An address on a server gives `None`.
    pub fn paths(&self) -> impl Iterator<Item = Option<PathBuf>> {
        self.0.iter().map(|address| {
            let rest = address.get(5..).filter(|_| {
                address
                    .get(..5)
                    .is_some_and(|scheme| scheme.eq_ignore_ascii_case("file:"))
            })?;
            // Between the slashes there can be the name of this computer.
            let path = match rest.strip_prefix("//") {
                Some(after) => &after[after.find('/')?..],
                None => rest,
            };
            path_from(decoded(path))
        })
    }

    pub fn to_uri_list(&self) -> String {
        self.0.iter().flat_map(|uri| [uri, "\r\n"]).collect()
    }

    /// Always a copy, see [`Self::from_gnome`].
    pub fn to_gnome(&self) -> String {
        format!("copy\n{}", self.0.join("\n"))
    }

    /// The paths, one on each line, for a program that only takes text.
    pub fn to_text(&self) -> Vec<u8> {
        let lines: Vec<Vec<u8>> = self
            .paths()
            .zip(&self.0)
            .map(|(path, address)| match path {
                Some(path) => path.into_os_string().into_encoded_bytes(),
                None => address.clone().into_bytes(),
            })
            .collect();
        lines.join(&b'\n')
    }
}

fn addresses(list: &str) -> Vec<String> {
    list.lines()
        .map(str::trim)
        .filter(|line| !line.starts_with('#') && line.contains(':'))
        .map(str::to_string)
        .collect()
}

#[cfg(unix)]
fn path_from(bytes: Vec<u8>) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    Some(std::ffi::OsString::from_vec(bytes).into())
}

#[cfg(not(unix))]
fn path_from(bytes: Vec<u8>) -> Option<PathBuf> {
    String::from_utf8(bytes).ok().map(PathBuf::from)
}

/// Replaces each `%C3` by its byte. A percent sign that starts nothing stays.
pub fn decoded(text: &str) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let [first, after @ ..] = rest {
        let escaped = after
            .get(..2)
            .filter(|digits| *first == b'%' && digits.iter().all(u8::is_ascii_hexdigit))
            .and_then(|digits| str::from_utf8(digits).ok())
            .and_then(|digits| u8::from_str_radix(digits, 16).ok());
        bytes.push(escaped.unwrap_or(*first));
        rest = &after[if escaped.is_some() { 2 } else { 0 }..];
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_becomes_a_copy_and_names_are_readable() {
        let copied = "cut\nfile:///home/ada/%C3%A9t%C3%A9%20100%25.png\nfile:///home/ada/Docs/";
        let files = FileList::from_gnome(copied.as_bytes());

        assert_eq!(files.len(), 2);
        assert_eq!(files.names().collect::<Vec<_>>(), ["été 100%.png", "Docs"]);
        assert!(files.to_gnome().starts_with("copy\nfile:///home/ada/%C3"));
        assert!(!files.to_gnome().contains("cut"));
        assert_eq!(
            FileList::from_uri_list(files.to_uri_list().as_bytes()),
            files,
            "what goes to the disk comes back the same"
        );
        #[cfg(unix)]
        assert_eq!(
            files.to_text(),
            "/home/ada/été 100%.png\n/home/ada/Docs/".as_bytes()
        );
    }

    #[test]
    fn a_list_of_links_is_not_a_list_of_files() {
        let list = |text: &str| FileList::from_uri_list(text.as_bytes());
        assert!(!list("https://example.org/a\r\n").has_files());
        assert!(!list("").has_files());
        assert!(!list("é\n").has_files());
        assert!(list("# copied\r\nfile:///a\r\n").has_files());
        assert_eq!(list("# copied\r\nfile:///a\r\n").len(), 1);
    }

    #[cfg(unix)]
    #[test]
    fn a_name_that_is_not_utf8_keeps_its_bytes() {
        use std::os::unix::ffi::OsStrExt;
        let files = FileList::from_uri_list(b"file://computer/odd%FF%zz%4\nsmb://nas/films/a\n");
        let paths: Vec<_> = files.paths().collect();
        assert_eq!(
            paths[0].as_ref().unwrap().as_os_str().as_bytes(),
            b"/odd\xff%zz%4"
        );
        assert_eq!(paths[1], None);
        assert_eq!(files.to_text(), b"/odd\xff%zz%4\nsmb://nas/films/a");
    }
}
