//! The colours and the sizes of one frame, worked out from the active palette,
//! the text size and the size of the screen.

use colony_ui::theme::{
    ColorExt, active_palette, contrast_on, contrast_ratio, effective_accent, is_high_contrast,
};
use colony_ui::{Typography, is_dyslexia_font};
use iced::Color;

/// The height of the screen in the design. The hand grows on a larger one, much
/// less than the screen does.
const DRAWN_FOR: f32 = 560.0;
const GROWTH: f32 = 2600.0;
const LARGEST: f32 = 1.4;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub typo: Typo,
    /// High contrast.
    pub strong: bool,
    /// The band that holds the hand.
    pub ground: Color,
    pub card: Color,
    /// The card that Enter takes.
    pub raised: Color,
    /// The edge of a card, and the disc of its number.
    pub line: Color,
    pub accent: Color,
    /// The globe of a link.
    pub link: Color,
    pub error: Color,
    pub warning: Color,
    /// The sheets of a list of files, the last one in front.
    pub sheets: [Color; 3],
}

/// [`Typography`], which cannot be compared.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Typo {
    pub regular: iced::Font,
    pub bold: iced::Font,
    pub scale: f32,
}

/// The colours of the words on one background.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ink {
    /// The title of the raised card.
    pub heading: Color,
    pub text: Color,
    pub muted: Color,
    /// The last line of a card, and the hints.
    pub faint: Color,
}

impl Look {
    /// `height` is that of the screen, or of the window that holds the hand.
    pub fn current(height: f32) -> Self {
        let palette = active_palette();
        let strong = is_high_contrast();
        // The band is the darkest colour of a dark theme, the lightest one of a
        // light theme.
        let ground = if palette.bg_primary.is_light() {
            palette.bg_primary
        } else {
            palette.bg_sidebar
        };
        let accent = effective_accent();
        // Some themes give two of these the same colour, or one that stands out.
        let apart = |color: Color, from: Color, part: f32| {
            if (1.06..2.0).contains(&contrast_ratio(color, from)) {
                color
            } else {
                mix(from, accent, part)
            }
        };
        let card = apart(palette.bg_card, ground, 0.07);
        let raised = apart(palette.bg_card_pressed, card, 0.12);
        // A lighter card leaves less contrast to its words. Its edge tells it too.
        let raised = if strong {
            mix(card, raised, 0.5)
        } else {
            raised
        };
        let line = if strong {
            palette.text_muted
        } else {
            apart(palette.border_subtle, card, 0.22)
        };

        let mut typo = Typography::current();
        if is_dyslexia_font() {
            // OpenDyslexic has one weight. Asked for a bold one, the text engine
            // takes another font.
            typo.bold = typo.regular;
        }
        let zoom = 1.0 + ((height - DRAWN_FOR) / GROWTH).max(0.0);

        let mut look = Self {
            typo: Typo {
                regular: typo.regular,
                bold: typo.bold,
                scale: typo.scale * zoom.min(LARGEST),
            },
            strong,
            ground,
            card,
            raised,
            line,
            accent,
            link: palette.success,
            error: palette.error,
            warning: palette.warning,
            sheets: if ground.is_light() {
                [0.88, 0.78, 0.66].map(|light| scaled(palette.border_subtle, light))
            } else {
                [1.3, 1.7, 2.2].map(|light| scaled(palette.border_subtle, light))
            },
        };
        look.link = readable(look.link, card, contrast_on(card), 3.0);
        look.standing_on(ground)
    }

    /// The same, for what stands on `ground`.
    fn standing_on(self, ground: Color) -> Self {
        let palette = active_palette();
        let shown = |color| readable(color, ground, contrast_on(ground), self.floor());
        Self {
            ground,
            error: shown(palette.error),
            warning: shown(palette.warning),
            ..self
        }
    }

    /// For the words and the buttons on the raised card.
    pub fn on_raised(&self) -> Self {
        self.standing_on(self.raised)
    }

    /// The contrast that small words need.
    fn floor(&self) -> f32 {
        if self.strong { 7.0 } else { 4.5 }
    }

    /// The words that are on `fill`: the band, a card.
    pub fn on(&self, fill: Color) -> Ink {
        let palette = active_palette();
        let end = if fill.is_light() {
            Color::BLACK
        } else {
            Color::WHITE
        };
        let text = readable(palette.text_primary, fill, end, self.floor());
        let shown = |color| readable(color, fill, text, self.floor());
        Ink {
            heading: end,
            text,
            muted: shown(palette.text_muted),
            faint: shown(palette.text_dim),
        }
    }

    /// Behind the letters that a search found, on `fill`: as strong as the main
    /// words allow. A line under them says it too.
    pub fn mark_on(&self, fill: Color) -> Color {
        let ink = self.on(fill);
        let floor = self.floor();
        (0u8..=10)
            .rev()
            .map(|part| mix(fill, self.accent, f32::from(part) / 20.0))
            .find(|mark| {
                let words = [ink.text, ink.heading];
                words
                    .iter()
                    .all(|word| contrast_ratio(*word, *mark) >= floor)
            })
            .unwrap_or(fill)
    }

    /// A length of the design. Everything holds words, so all of it follows
    /// their size.
    pub fn px(&self, length: f32) -> f32 {
        length * self.typo.scale
    }

    /// The size of a text of the design.
    pub fn size(&self, size: f32) -> f32 {
        self.px(size).round()
    }

    /// The ring around the control that the keyboard is on.
    pub fn ring(&self) -> Color {
        contrast_on(self.ground)
    }

    /// The outline of a control on the band, and the signs that are no letters.
    pub fn edge(&self) -> Color {
        let faded = mix(self.ground, self.accent, 0.4);
        readable(faded, self.ground, self.accent_on(self.ground), 3.0)
    }

    /// The accent as a colour of letters, on `fill`.
    pub fn accent_on(&self, fill: Color) -> Color {
        let floor = if self.strong { 4.5 } else { 3.0 };
        readable(self.accent, fill, contrast_on(fill), floor)
    }
}

/// `color` mixed with a part of `other`, from 0 to 1.
pub fn mix(color: Color, other: Color, part: f32) -> Color {
    let blend = |a: f32, b: f32| a + (b - a) * part;
    Color {
        r: blend(color.r, other.r),
        g: blend(color.g, other.g),
        b: blend(color.b, other.b),
        a: blend(color.a, other.a),
    }
}

/// The same tint, lighter or darker.
fn scaled(color: Color, light: f32) -> Color {
    let part = |part: f32| (part * light).min(0.9);
    Color::from_rgb(part(color.r), part(color.g), part(color.b))
}

/// Some palettes have pale secondary colours. They move towards `strong` until
/// their contrast with the background reaches `floor`.
fn readable(color: Color, background: Color, strong: Color, floor: f32) -> Color {
    (0u8..=20)
        .map(|step| mix(color, strong, f32::from(step) / 20.0))
        .find(|color| contrast_ratio(*color, background) >= floor)
        .unwrap_or(strong)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::demo::with_globals;
    use colony_ui::theme::{THEME_FAMILIES, set_active_theme, set_high_contrast};

    #[test]
    fn every_theme_stays_readable_on_the_band_and_on_the_cards() {
        with_globals(|| {
            for (family, variant) in THEME_FAMILIES
                .iter()
                .flat_map(|family| family.variants.iter().map(move |v| (family.key, v.key)))
            {
                for strong in [false, true] {
                    set_active_theme(family, variant);
                    set_high_contrast(strong);
                    let look = Look::current(DRAWN_FOR);
                    let floor = if strong { 6.0 } else { 4.4 };
                    for (fill, place) in [
                        (look.ground, "band"),
                        (look.card, "card"),
                        (look.raised, "raised card"),
                    ] {
                        let ink = look.on(fill);
                        for (color, what) in [
                            (ink.heading, "titles"),
                            (ink.text, "texts"),
                            (ink.muted, "second lines"),
                            (ink.faint, "last lines"),
                        ] {
                            let contrast = contrast_ratio(color, fill);
                            assert!(
                                contrast >= floor,
                                "{family} {variant}, {place}: {what} at {contrast}"
                            );
                        }
                        let mark = look.mark_on(fill);
                        for ink in [ink.heading, ink.text] {
                            assert!(
                                contrast_ratio(ink, mark) >= floor,
                                "{family} {variant}: marks"
                            );
                        }
                        let under = contrast_ratio(look.accent_on(fill), fill);
                        assert!(
                            under >= 3.0,
                            "{family} {variant}, {place}: marks at {under}"
                        );
                    }
                    let seen = |a, b, what| {
                        assert!(contrast_ratio(a, b) >= 1.05, "{family} {variant}: {what}");
                    };
                    seen(look.card, look.ground, "a card on the band");
                    seen(look.raised, look.card, "the raised card");
                    seen(look.line, look.card, "the edge of a card");
                    seen(look.sheets[2], look.card, "the files");
                    for look in [look, look.on_raised()] {
                        let edge = contrast_ratio(look.edge(), look.ground);
                        assert!(edge >= 3.0, "{family} {variant}: buttons at {edge}");
                        for color in [look.warning, look.error] {
                            let contrast = contrast_ratio(color, look.ground);
                            assert!(
                                contrast >= floor,
                                "{family} {variant}: alarms at {contrast}"
                            );
                        }
                    }
                }
            }
        });
    }
}
