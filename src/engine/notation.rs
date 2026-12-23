//! The ways to write a colour. Each one gives the same colour when it is read
//! again, to the last of its 256 steps.

use csscolorparser::Color;

/// Red, green, blue and opacity.
type Rgba = [u8; 4];

/// The colour as CSS and Rust write it. The names of the notations are the same
/// in every language.
pub fn all(rgba: Rgba) -> [(&'static str, String); 5] {
    [
        ("HEX", hex(rgba)),
        ("RGB", rgb(rgba)),
        ("HSL", hsl(rgba)),
        ("OKLCH", oklch(rgba)),
        ("iced", iced(rgba)),
    ]
}

fn hex([red, green, blue, opacity]: Rgba) -> String {
    let color = format!("#{red:02x}{green:02x}{blue:02x}");
    if opacity == 255 {
        color
    } else {
        format!("{color}{opacity:02x}")
    }
}

/// " / 50%", or nothing for a colour that hides what is under it.
fn veil(opacity: u8) -> String {
    if opacity == 255 {
        return String::new();
    }
    let percent = f64::from(opacity) / 255.0 * 100.0;
    let is_same = |percent: f64| (percent / 100.0 * 255.0).round() as u8 == opacity;
    let round = percent.round();
    let percent = if is_same(round) {
        round
    } else {
        rounded(percent, 1)
    };
    format!(" / {percent}%")
}

fn rounded(number: f64, decimals: i32) -> f64 {
    let scale = 10_f64.powi(decimals);
    // Not "-0".
    (number * scale).round() / scale + 0.0
}

fn rgb([red, green, blue, opacity]: Rgba) -> String {
    format!("rgb({red} {green} {blue}{})", veil(opacity))
}

/// With as few decimals as it takes to read the same colour again.
fn shortest(rgba: Rgba, write: impl Fn(i32) -> String) -> String {
    let is_same =
        |text: &String| csscolorparser::parse(text).is_ok_and(|color| color.to_rgba8() == rgba);
    (0..4).map(&write).find(is_same).unwrap_or_else(|| write(4))
}

fn hsl(rgba: Rgba) -> String {
    let [red, green, blue, opacity] = rgba;
    let [hue, saturation, light, _] = Color::from_rgba8(red, green, blue, 255)
        .to_hsla()
        .map(f64::from);
    shortest(rgba, |decimals| {
        format!(
            "hsl({} {}% {}%{})",
            rounded(hue, decimals),
            rounded(saturation * 100.0, decimals),
            rounded(light * 100.0, decimals),
            veil(opacity)
        )
    })
}

fn oklch(rgba: Rgba) -> String {
    let [red, green, blue, opacity] = rgba;
    let [light, chroma, hue, _] = Color::from_rgba8(red, green, blue, 255)
        .to_oklcha()
        .map(f64::from);
    // A grey has no hue, and this one would be noise.
    let hue = if chroma < 0.000_5 {
        0.0
    } else {
        hue.to_degrees().rem_euclid(360.0)
    };
    shortest(rgba, |decimals| {
        format!(
            "oklch({}% {} {}{})",
            rounded(light * 100.0, decimals + 1),
            rounded(chroma, decimals + 2),
            rounded(hue, decimals),
            veil(opacity)
        )
    })
}

fn iced([red, green, blue, opacity]: Rgba) -> String {
    if opacity == 255 {
        return format!("Color::from_rgb8({red}, {green}, {blue})");
    }
    let part = |decimals| rounded(f64::from(opacity) / 255.0, decimals);
    let is_same = |part: &f64| (part * 255.0).round() as u8 == opacity;
    let part = (1..=3).map(part).find(is_same).unwrap_or(part(4));
    format!("Color::from_rgba8({red}, {green}, {blue}, {part:?})")
}

/// Reads what [`iced`] writes, with or without the path of the type.
pub fn from_iced(text: &str) -> Option<Rgba> {
    let (before, rest) = text.split_once("from_rgb")?;
    if !(before.is_empty() || before.ends_with("Color::")) {
        return None;
    }
    let (has_opacity, rest) = match rest.strip_prefix("a8(") {
        Some(rest) => (true, rest),
        None => (false, rest.strip_prefix("8(")?),
    };
    let parts: Vec<&str> = rest.strip_suffix(')')?.split(',').map(str::trim).collect();
    let step = |part: &str| match part.strip_prefix("0x") {
        Some(digits) => u8::from_str_radix(digits, 16).ok(),
        None => part.parse().ok(),
    };
    let opacity = match (has_opacity, parts.as_slice()) {
        (false, [_, _, _]) => 255,
        (true, [_, _, _, part]) => {
            let part: f64 = part.parse().ok()?;
            (part.clamp(0.0, 1.0) * 255.0).round() as u8
        }
        _ => return None,
    };
    Some([step(parts[0])?, step(parts[1])?, step(parts[2])?, opacity])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Face;
    use crate::engine::recognise;

    #[test]
    fn the_notations_are_those_that_people_write() {
        let all = |rgba| all(rgba).map(|(_, text)| text);
        assert_eq!(
            all([255, 124, 30, 255]),
            [
                "#ff7c1e",
                "rgb(255 124 30)",
                "hsl(25.1 100% 55.9%)",
                "oklch(72.671% 0.1847 49.29)",
                "Color::from_rgb8(255, 124, 30)",
            ]
        );
        assert_eq!(
            all([255, 0, 0, 128])[1..3],
            ["rgb(255 0 0 / 50%)", "hsl(0 100% 50% / 50%)"]
        );
        assert_eq!(all([255, 255, 255, 255])[3], "oklch(100% 0 0)");
        assert_eq!(all([1, 2, 3, 128])[4], "Color::from_rgba8(1, 2, 3, 0.5)");
    }

    #[test]
    fn every_notation_gives_the_same_colour_again() {
        let steps = |by| (0u8..=255).step_by(by).chain([254, 255]);
        for red in steps(23) {
            for green in steps(29) {
                for blue in steps(31) {
                    for opacity in [0, 1, 3, 77, 128, 254, 255] {
                        let rgba = [red, green, blue, opacity];
                        for (name, text) in all(rgba) {
                            let read = match recognise::text(&text) {
                                Face::Colour { rgba, .. } => rgba,
                                other => panic!("{text}: {other:?}"),
                            };
                            assert_eq!(read, rgba, "{name}: {text}");
                            assert!(text.len() < 48, "{text}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_colour_of_iced_is_one_and_other_calls_are_not() {
        assert_eq!(
            from_iced("Color::from_rgb8(0xff, 124, 30)"),
            Some([255, 124, 30, 255])
        );
        assert_eq!(
            from_iced("iced::Color::from_rgb8(1,2,3)"),
            Some([1, 2, 3, 255])
        );
        for text in [
            "Color::from_rgb8(256, 0, 0)",
            "Color::from_rgb8(1, 2)",
            "Color::from_rgb8(1, 2, 3, 4)",
            "Color::from_rgba8(1, 2, 3, NaN)x",
            "Color::from_rgb(1.0, 0.0, 0.0)",
            "let a = from_rgb8(1, 2, 3)",
        ] {
            assert_eq!(from_iced(text), None, "{text}");
        }
    }
}
