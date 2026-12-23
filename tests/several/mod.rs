//! Texts with their formatting, and several cards at once.

use super::*;

const HTML: &str = "text/html";
const RTF: &str = "text/rtf";
/// Every name under which a program asks for a plain text.
const PLAIN: [&str; 5] = [TEXT, "text/plain", "UTF8_STRING", "STRING", "TEXT"];

fn formatted(text: &str, html: &str) -> Copy {
    vec![
        (HTML, bytes(html)),
        (RTF, bytes(format!("{{\\rtf1 {text}}}"))),
        ("text/plain", bytes(text)),
    ]
}

#[test]
fn a_text_is_given_back_with_its_formatting_or_without() {
    let world = World::new();
    let card = world.copy(formatted("bold", "<b>bold</b>"));
    assert!(card.is_formatted);
    assert_eq!(world.desktop.requests(), ["text/plain", HTML, RTF]);
    world.copy(text("newer"));

    world.ask(Request::Take(card.id));
    assert_eq!(world.desktop.paste(HTML), b"<b>bold</b>");
    assert_eq!(world.desktop.paste(RTF), b"{\\rtf1 bold}");
    for name in PLAIN {
        assert_eq!(world.desktop.paste(name), b"bold", "{name}");
    }

    // It is there already, and has to change all the same.
    world.ask(Request::TakePlain(card.id));
    let types = world.desktop.offered().unwrap();
    assert!(
        !types.iter().any(|name| name == HTML || name == RTF),
        "{types:?}"
    );
    assert_eq!(world.desktop.paste(TEXT), b"bold");
    let offers = world.desktop.offers();
    world.ask(Request::TakePlain(card.id));
    assert_eq!(world.desktop.offers(), offers, "nothing to change");
    world.ask(Request::Take(card.id));
    assert_eq!(world.desktop.paste(HTML), b"<b>bold</b>");

    // Its own offers are no new copies.
    assert_eq!(world.texts(), ["bold", "newer"]);
}

#[test]
fn the_formatting_comes_back_with_a_program_that_has_ended() {
    let world = World::new();
    let editor = program();
    world.hyprland.focus("org.example.Editor", editor.id());
    world.copy(formatted("kept", "<i>kept</i>"));
    end(editor);
    world.desktop.empty();
    until("the copy is back", || world.desktop.offered());
    assert_eq!(world.desktop.paste(HTML), b"<i>kept</i>");
    assert_eq!(world.desktop.paste("text/plain"), b"kept");
}

#[test]
fn formatting_that_does_not_come_costs_a_moment_and_no_card() {
    let world = World::new();
    let large = "x".repeat(1_000_001);
    for (number, html) in [
        Reply::Half(b"<b>".to_vec()),
        Reply::Endless,
        bytes(large),
        bytes(""),
    ]
    .into_iter()
    .enumerate()
    {
        let words = format!("text {number}");
        let start = Instant::now();
        let card = world.copy(vec![(HTML, html), (TEXT, bytes(&words))]);
        assert!(!card.is_formatted, "{number}");
        assert!(start.elapsed() < Duration::from_secs(2), "{number}");
        assert_eq!(world.texts()[0], words);
    }
    // As large as it can be.
    let large = "x".repeat(1_000_000);
    let card = world.copy(vec![(HTML, bytes(&large)), (TEXT, bytes("large"))]);
    assert!(card.is_formatted && card.bytes == 1_000_005);
}

/// The HTML tells that it is a text, and its start was read by then.
#[test]
fn the_formatting_of_a_spreadsheet_is_whole() {
    let world = World::new();
    let table = format!("<table>{}</table>", "<td>12</td>".repeat(20_000));
    let card = world.copy(vec![
        (HTML, bytes(&table)),
        (TEXT, bytes("12")),
        ("image/png", bytes(png(30, 10))),
    ]);
    assert!(card.is_formatted);
    assert_eq!(world.desktop.requests(), [HTML, TEXT]);
    world.copy(text("newer"));
    world.ask(Request::Take(card.id));
    assert!(world.desktop.paste(HTML) == table.as_bytes());

    // The HTML of a picture is no formatting.
    let card = world.copy(vec![
        (HTML, bytes("<img src=a>")),
        (TEXT, bytes("https://example.org/a.png")),
        ("image/png", bytes(png(31, 10))),
    ]);
    assert!(!card.is_formatted);
}
