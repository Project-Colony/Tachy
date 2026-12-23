//! `tachy status`, `list` and `show`: what the daemon says, and what the history
//! holds. They work without the daemon too.

use super::BINARY;
use crate::app::paused;
use crate::engine::control::{self, Became, LastCopy, Refusal, Request, Status};
use crate::engine::history::{self, MOST_PINS, Space};
use crate::engine::{Card, CardId, Content, Face, History, Places, openings};
use crate::i18n::{t, t_with};
use crate::wording;
use serde_json::{Map, Value, json};
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;

/// What a command writes, and whether it went well.
pub struct Said {
    pub text: Vec<u8>,
    pub is_well: bool,
}

impl Said {
    fn well(text: impl Into<Vec<u8>>) -> Self {
        Self {
            text: text.into(),
            is_well: true,
        }
    }

    /// Writes it all, unless whoever reads has seen enough.
    pub fn write(&self) -> io::Result<()> {
        let mut out = io::stdout().lock();
        match out.write_all(&self.text).and_then(|()| out.flush()) {
            Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
            written => written,
        }
    }
}

type Report = Result<Said, String>;

/// Something of the history, or nothing when nothing was ever kept.
fn look<T: Default>(
    places: &Places,
    work: impl Fn(&History) -> history::Result<T>,
) -> Result<T, String> {
    let found = History::look(places, work).map_err(|problem| wording::storage(&problem))?;
    Ok(found.unwrap_or_default())
}

/// It goes well when the clipboard is followed.
pub fn status(places: &Places, as_json: bool) -> Report {
    let answer = control::ask(places, Request::Status);
    let (loose, space) = look(places, |history| {
        let cards = history.cards()?;
        let loose = cards.iter().filter(|card| !card.pinned).count();
        Ok((loose, history.space()?))
    })?;
    let openings: Vec<_> = openings::read(places)
        .iter()
        .map(|time| time.as_millis() as u64)
        .collect();
    let text = if as_json {
        let status = status_json(&answer, loose, &space, &openings);
        format!("{status:#}\n")
    } else {
        status_words(&answer, loose, &space, &openings)
    };
    Ok(Said {
        text: text.into(),
        is_well: answer.is_ok(),
    })
}

fn status_words(
    answer: &Result<Status, Refusal>,
    loose: usize,
    space: &Space,
    openings: &[u64],
) -> String {
    let mut lines = Vec::new();
    match answer {
        Ok(status) => {
            lines.push(if status.protocol.is_empty() {
                t("status_follows_unknown").to_string()
            } else {
                t_with("status_follows", &[("protocol", &status.protocol)])
            });
            if !status.is_current() {
                lines.push(wording::other_version(&status.version));
            }
            if status.paused {
                lines.push(paused(status));
            }
            if status.skips {
                lines.push(t("state_skips").to_string());
            }
            lines.push(last_words(status.last.as_ref()));
            if let Some(pile) = &status.pile {
                lines.push(wording::pile_left(Some(pile)));
            }
            if status.has_history_in_memory {
                lines.push(t("status_history_in_memory").to_string());
            }
            if let Some(problem) = &status.not_moved {
                let reason = wording::storage(problem);
                lines.push(t_with("state_not_moved", &[("reason", &reason)]));
            }
            if let Some(problem) = &status.in_memory {
                let reason = wording::storage(problem);
                lines.push(t_with("state_in_memory", &[("reason", &reason)]));
            }
        }
        Err(Refusal::NotRunning) => lines.push(t("status_stopped").to_string()),
        Err(refusal) => lines.push(wording::refusal(refusal)),
    }
    lines.push(t_with(
        "status_cards",
        &[
            ("cards", &loose.to_string()),
            ("size", &wording::size(space.history)),
        ],
    ));
    lines.push(t_with(
        "status_pins",
        &[
            ("cards", &space.pin_count.to_string()),
            ("most", &MOST_PINS.to_string()),
            ("size", &wording::size(space.pins)),
        ],
    ));
    if !openings.is_empty() {
        let times: Vec<_> = openings.iter().map(u64::to_string).collect();
        lines.push(t_with("status_openings", &[("times", &times.join(" "))]));
    }
    lines.push(String::new());
    lines.join("\n")
}

fn last_words(last: Option<&LastCopy>) -> String {
    let Some(last) = last else {
        return t("status_last_none").to_string();
    };
    let age = wording::age(history::now() - last.at);
    let key = match &last.became {
        Became::Kept(_) => "status_last_kept",
        Became::Reading => "status_last_reading",
        Became::Refused(reason) => match wording::not_kept(reason) {
            Some(words) => return words,
            None => "status_last_blank",
        },
    };
    t_with(key, &[("age", &age)])
}

/// The name of a reason, without what comes with it.
fn name(reason: impl serde::Serialize) -> Value {
    match serde_json::to_value(reason) {
        Ok(Value::Object(fields)) => fields.keys().next().cloned().into(),
        Ok(name) => name,
        Err(_) => Value::Null,
    }
}

fn status_json(
    answer: &Result<Status, Refusal>,
    loose: usize,
    space: &Space,
    openings: &[u64],
) -> Value {
    let mut said = json!({
        "daemon": match answer {
            Ok(_) => json!("running"),
            Err(Refusal::NotRunning) => json!("stopped"),
            Err(refusal) => name(refusal),
        },
        "space": {
            "cards": loose,
            "bytes": space.history,
            "pinned_cards": space.pin_count,
            "pinned_bytes": space.pins,
        },
        "openings_ms": openings,
    });
    let Ok(status) = answer else {
        return said;
    };
    let last = status.last.as_ref().map(|last| {
        let (result, card, reason) = match &last.became {
            Became::Kept(card) => ("kept", Some(card.number()), Value::Null),
            Became::Reading => ("arriving", None, Value::Null),
            Became::Refused(reason) => ("not_kept", None, name(reason)),
        };
        json!({"at": last.at, "result": result, "card": card, "reason": reason})
    });
    let more = json!({
        "version": status.version,
        "protocol": status.protocol,
        "paused": status.paused,
        "paused_until": status.paused_until,
        "skips_next": status.skips,
        "last_copy": last,
        "on_clipboard": status.on_clipboard,
        "pile": status.pile,
        "history_in_memory": status.has_history_in_memory,
        "windows": status.windows,
        "only_in_memory": status.in_memory.as_ref().map(name),
    });
    if let (Value::Object(said), Value::Object(more)) = (&mut said, more) {
        said.extend(more);
    }
    said
}

/// Nothing of what the cards hold, unless `with_content`.
pub fn list(places: &Places, as_json: bool, with_content: bool) -> Report {
    let cards = look(places, History::cards)?;
    let content = |card: &Card| match with_content {
        true => look(places, |history| history.content(card.id)),
        false => Ok(None),
    };
    if as_json {
        let list: Vec<_> = cards
            .iter()
            .map(|card| Ok(card_json(card, with_content, content(card)?)))
            .collect::<Result<_, String>>()?;
        return Ok(Said::well(format!("{:#}\n", Value::Array(list))));
    }
    if cards.is_empty() {
        return Ok(Said::well(format!("{}\n", t("cli_no_cards"))));
    }
    let now = history::now();
    let mut text = String::new();
    for card in &cards {
        let mut about = vec![kind_words(&card.face)];
        about.extend(card.source.as_ref().map(|source| source.name.clone()));
        about.extend(card.pinned.then(|| t("list_pinned").to_string()));
        let line = format!(
            "{}  {:>12}  {:>12}  {}",
            card.id.number(),
            wording::age(now - card.copied_at),
            wording::size(card.bytes),
            about.join(", ")
        );
        text.push_str(&shown(&line));
        text.push('\n');
        if with_content {
            let start = start_of(&card.face);
            let start: String = start.lines().next().unwrap_or_default().into();
            text.push_str(&format!("    {}\n", shown(&start)));
        }
    }
    Ok(Said::well(text))
}

/// Without the signs that would do something to a terminal.
fn shown(text: &str) -> String {
    let is_plain = |sign: &char| !sign.is_control() || matches!(sign, '\n' | '\t');
    text.chars().filter(is_plain).collect()
}

fn kind_words(face: &Face) -> String {
    match face {
        Face::Text { lines, .. } if *lines > 1 => {
            let lines = t_with("kind_lines", &[("count", &lines.to_string())]);
            format!("{}, {lines}", t("kind_text"))
        }
        Face::Text { .. } => t("kind_text").to_string(),
        Face::Link { .. } => t("kind_link").to_string(),
        Face::Colour { .. } => t("kind_colour").to_string(),
        Face::Picture { size: None, .. } => t("kind_picture").to_string(),
        Face::Picture {
            size: Some((width, height)),
            ..
        } => format!("{}, {width} x {height}", t("kind_picture")),
        Face::Files { count: 1, .. } => t("kind_file").to_string(),
        Face::Files { count, .. } => t_with("kind_files", &[("count", &count.to_string())]),
    }
}

/// What tells a card from the others, on one line.
fn start_of(face: &Face) -> String {
    match face {
        Face::Text { start, .. } => start.clone(),
        Face::Link { host, path } if path.is_empty() => host.clone(),
        Face::Link { host, path } => format!("{host}/{path}"),
        Face::Colour { text, .. } => text.clone(),
        Face::Picture { name, .. } => name
            .clone()
            .unwrap_or_else(|| t("picture_without_name").to_string()),
        Face::Files { first, .. } => first.clone(),
    }
}

fn card_json(card: &Card, with_content: bool, content: Option<Content>) -> Value {
    let kind = match &card.face {
        Face::Text { .. } => "text",
        Face::Link { .. } => "link",
        Face::Colour { .. } => "colour",
        Face::Picture { .. } => "picture",
        Face::Files { .. } => "files",
    };
    let mut fields = Map::new();
    let mut set = |name: &str, value: Value| fields.insert(name.to_string(), value);
    set("id", card.id.number().into());
    set("kind", kind.into());
    set("copied_at", card.copied_at.into());
    set("bytes", card.bytes.into());
    set("pinned", card.pinned.into());
    set("formatted", card.is_formatted.into());
    set(
        "source",
        json!(card.source.as_ref().map(|source| &source.name)),
    );
    match &card.face {
        Face::Picture {
            size: Some((width, height)),
            ..
        } => {
            set("width", (*width).into());
            set("height", (*height).into());
        }
        Face::Files { count, .. } => {
            set("files", (*count).into());
        }
        _ => {}
    }
    if with_content {
        match content {
            Some(Content::Text(text)) => {
                set("text", String::from_utf8_lossy(&text).into());
            }
            Some(Content::Files(files)) => {
                // An address on a server is no path.
                let path = |path: Option<PathBuf>| Some(path?.to_string_lossy().into_owned());
                set("paths", files.paths().map(path).collect::<Vec<_>>().into());
            }
            // Its bytes are for `tachy show`.
            Some(Content::Picture { mime_type, .. }) => {
                set("type", mime_type.into());
            }
            None => {}
        }
        if let Face::Picture { name, .. } = &card.face {
            set("name", json!(name));
        }
        set("page", json!(card.page));
        set("label", json!(card.name));
    }
    Value::Object(fields)
}

/// The content of a card, byte for byte, unless a terminal shows it.
pub fn show(places: &Places, card: CardId) -> Report {
    let content = look(places, |history| history.content(card))?
        .ok_or_else(|| wording::refusal(&Refusal::NoCard))?;
    let on_a_terminal = io::stdout().is_terminal();
    let bytes = match content {
        Content::Text(text) if on_a_terminal => {
            let text = shown(&String::from_utf8_lossy(&text));
            format!("{}\n", text.trim_end_matches('\n')).into_bytes()
        }
        Content::Text(text) => text,
        Content::Files(files) => {
            let mut paths = files.to_text();
            paths.push(b'\n');
            paths
        }
        Content::Picture { mime_type, .. } if on_a_terminal => {
            let kind = mime_type.strip_prefix("image/").unwrap_or("png");
            let number = card.number().to_string();
            return Err(t_with(
                "cli_show_picture",
                &[
                    ("bin", BINARY),
                    ("card", &number),
                    ("file", &format!("image.{kind}")),
                ],
            ));
        }
        Content::Picture { bytes, .. } => bytes,
    };
    Ok(Said::well(bytes))
}
