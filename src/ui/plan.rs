//! Where the cards stand. Lengths are those of the design, 1160 by 560, times
//! the size of the texts.

use super::look::Look;
use iced::{Rectangle, Size};

const CARD: Size = Size::new(190.0, 190.0);
const RAISED: Size = Size::new(270.0, 222.0);
/// Between the hand and the sides of the screen.
pub const MARGIN: f32 = 30.0;
const GAP: f32 = 15.0;
/// On both sides of the raised card.
const WIDE_GAP: f32 = 20.0;
/// The width of the card that is seen from close, or this many times its height
/// if that is more: a picture needs it on a large screen.
const WIDEST: f32 = 880.0;
const SHAPE: f32 = 1.5;
/// How much of its neighbours it leaves on each side.
const SIDES: f32 = 56.0;
/// Two cards and a part of the next one do not fit on less than this.
pub const NARROW: f32 = 640.0;
/// How much of the next card shows beside the raised one, so that the hand
/// seems to go on.
const PEEK: f32 = 0.45;

/// A folded pinned card shows its edge, this wide, over that of the one before.
const EDGE: f32 = 26.0;
const EDGE_STEP: f32 = 9.0;
/// All the edges together take no more than this and one edge.
const EDGES: f32 = 72.0;
/// Between the fanned pinned cards and the last copies, more than a gap.
const APART: f32 = 22.0;

/// How high the hand is when it has the room.
pub fn height(look: &Look) -> f32 {
    look.px(RAISED.height)
}

fn margin(look: &Look, width: f32) -> f32 {
    look.px(MARGIN).min(width * 0.05)
}

/// The size of a card that is seen from close, on a screen of this width.
pub fn closest(look: &Look, width: f32, height: f32) -> Size {
    let sides = if width < look.px(NARROW) {
        margin(look, width)
    } else {
        margin(look, width) + look.px(SIDES)
    };
    let widest = look.px(WIDEST).max(height * SHAPE);
    Size::new(widest.min(width - 2.0 * sides).max(1.0), height)
}

/// A row of cards, of which one is raised.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plan {
    card: Size,
    raised: Size,
    /// The size of the raised card when it is seen from close.
    close: Option<Size>,
    margin: f32,
    gap: f32,
    wide_gap: f32,
    /// Of the screen.
    width: f32,
    count: usize,
    chosen: usize,
    /// How many of the first cards are pinned.
    pins: usize,
    /// They are folded into their edges.
    is_folded: bool,
    edge: f32,
    edge_step: f32,
    apart: f32,
}

impl Plan {
    pub fn new(look: &Look, area: Size, count: usize, chosen: usize) -> Self {
        let margin = margin(look, area.width);
        let widest = (area.width - 2.0 * margin).max(1.0);
        let taken_from_height = (look.px(RAISED.height) - area.height).max(0.0);
        let fitted = |size: Size| {
            Size::new(
                look.px(size.width).min(widest),
                (look.px(size.height) - taken_from_height).max(1.0),
            )
        };
        Self {
            card: fitted(CARD),
            raised: fitted(RAISED),
            close: None,
            margin,
            gap: look.px(GAP),
            wide_gap: look.px(WIDE_GAP),
            width: area.width,
            count,
            chosen,
            pins: 0,
            is_folded: false,
            edge: look.px(EDGE),
            edge_step: look.px(EDGE_STEP),
            apart: look.px(APART),
        }
    }

    /// The first cards are pinned ones. They are `fanned` as the others, or they
    /// show their edges only.
    pub fn with_pins(mut self, pins: usize, fanned: bool) -> Self {
        self.pins = pins;
        // The raised card is never folded.
        self.is_folded = !fanned && self.chosen >= pins;
        let steps = pins.saturating_sub(1).max(1) as f32;
        self.edge_step *= (EDGES / (steps * EDGE_STEP)).min(1.0);
        self
    }

    /// Whether only the edge of this card shows.
    pub fn is_folded(&self, card: usize) -> bool {
        self.is_folded && card < self.pins
    }

    /// Every card as wide as the raised one.
    pub fn with_wide_cards(mut self) -> Self {
        self.card.width = self.raised.width;
        self
    }

    /// The raised card is as large as this, and the others make room.
    pub fn with_close_card(mut self, size: Size) -> Self {
        self.close = Some(size);
        self
    }

    /// The width of the raised card once it has its place.
    fn raised_width(&self) -> f32 {
        self.close.unwrap_or(self.raised).width
    }

    pub fn chosen(&self) -> usize {
        self.chosen
    }

    /// The left side of a card, from the left side of the first one.
    pub fn left(&self, card: usize) -> f32 {
        if self.is_folded(card) {
            return card as f32 * self.edge_step;
        }
        let step = self.card.width + self.gap;
        // Where the row would start without the folded cards, or the gap after
        // those that are not.
        let start = match self.pins {
            0 => 0.0,
            _ if card < self.pins => 0.0,
            pins if self.is_folded => {
                let edges = (pins - 1) as f32 * self.edge_step + self.edge + self.gap;
                edges - pins as f32 * step
            }
            _ => self.apart,
        };
        let more_gap = self.wide_gap - self.gap;
        let first = if self.is_folded { self.pins } else { 0 };
        let before = if self.chosen > first { more_gap } else { 0.0 };
        let extra = match card.cmp(&self.chosen) {
            std::cmp::Ordering::Less => 0.0,
            std::cmp::Ordering::Equal => before,
            std::cmp::Ordering::Greater => {
                before + self.raised_width() - self.card.width + more_gap
            }
        };
        start + card as f32 * step + extra
    }

    /// The size of a card that has risen by a part, from 0 to 1.
    pub fn size(&self, risen: f32) -> Size {
        let between = |low: f32, high: f32| low + (high - low) * risen;
        Size::new(
            between(self.card.width, self.raised.width),
            between(self.card.height, self.raised.height),
        )
    }

    /// How far the hand slides to show the raised card and a part of its
    /// neighbours, moving as little as it can `from` where it is.
    pub fn slide(&self, from: f32) -> f32 {
        let room = self.width - 2.0 * self.margin;
        let last = self.count.saturating_sub(1);
        let whole = self.left(last) + self.width_of(last);
        let peek = |is_end: bool| if is_end { 0.0 } else { self.card.width * PEEK };
        let left = self.left(self.chosen);
        let right = left + self.raised_width();
        // The first card is shown whole as soon as it can.
        let first = if self.is_folded { self.pins } else { 0 };
        let furthest = if self.chosen <= first + 1 {
            0.0
        } else {
            left - peek(false)
        };
        let nearest = right + peek(self.chosen >= last) - room;
        let slide = if nearest > furthest {
            // No room for the neighbours.
            (left + right - room) / 2.0
        } else {
            from.clamp(nearest, furthest)
        };
        slide.clamp(0.0, (whole - room).max(0.0))
    }

    fn width_of(&self, card: usize) -> f32 {
        if self.is_folded(card) {
            self.edge
        } else if card == self.chosen {
            self.raised_width()
        } else {
            self.card.width
        }
    }

    /// How wide a card is that has been folded by a part, from 0 to 1. `width` is
    /// that of the whole card.
    pub fn shown(&self, width: f32, folded: f32) -> f32 {
        width + (self.edge.min(width) - width) * folded
    }

    /// The place of a card in the area.
    pub fn place(&self, left: f32, slide: f32, risen: f32) -> Rectangle {
        let size = self.size(risen);
        Rectangle {
            x: self.margin + left - slide,
            y: (self.raised.height - size.height) / 2.0,
            width: size.width,
            height: size.height,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::demo::with_globals;

    fn plan(width: f32, count: usize, chosen: usize) -> Plan {
        let look = Look::current(560.0);
        Plan::new(&look, Size::new(width, 222.0), count, chosen)
    }

    #[test]
    fn five_cards_fill_the_screen_of_the_design() {
        with_globals(|| {
            let plan = plan(1160.0, 5, 1);
            assert_eq!(plan.slide(0.0), 0.0);
            let place = |card: usize| {
                let risen = f32::from(u8::from(card == 1));
                plan.place(plan.left(card), 0.0, risen)
            };
            assert_eq!((place(0).x, place(0).y), (30.0, 16.0));
            assert_eq!((place(1).x, place(1).y), (240.0, 0.0));
            assert_eq!((place(1).width, place(1).height), (270.0, 222.0));
            assert_eq!(place(2).x, 530.0);
            assert_eq!(place(4).x + place(4).width, 1130.0);
        });
    }

    #[test]
    fn the_raised_card_is_always_whole_with_a_part_of_the_next() {
        with_globals(|| {
            for width in [240.0, 700.0, 1160.0, 3440.0] {
                let mut slide = 0.0;
                for chosen in (0..200).chain((0..200).rev()) {
                    let plan = plan(width, 200, chosen);
                    slide = plan.slide(slide);
                    let raised = plan.place(plan.left(chosen), slide, 1.0);
                    assert!(
                        raised.x >= 0.0 && raised.x + raised.width <= width,
                        "{chosen} of a screen of {width}: {raised:?}"
                    );
                    if chosen > 0 && width > 700.0 {
                        let before = plan.place(plan.left(chosen - 1), slide, 0.0);
                        assert!(before.x + before.width > 30.0, "{chosen} at {width}");
                    }
                }
                assert_eq!(slide, 0.0, "back at the start");
            }
        });
    }

    #[test]
    fn a_card_seen_from_close_pushes_its_neighbours_and_stays_whole() {
        with_globals(|| {
            let look = Look::current(560.0);
            for width in [240.0, 700.0, 1160.0, 3440.0] {
                let close = closest(&look, width, 400.0);
                assert!(close.width <= width && close.width <= 880.0);
                let mut slide = 0.0;
                for chosen in 0..20 {
                    let plan = plan(width, 20, chosen).with_close_card(close);
                    slide = plan.slide(slide);
                    let left = plan.place(plan.left(chosen), slide, 1.0).x;
                    assert!(
                        left >= -0.5 && left + close.width <= width + 0.5,
                        "{chosen} on {width}: {left}"
                    );
                    if chosen > 0 {
                        let before = plan.place(plan.left(chosen - 1), slide, 0.0);
                        assert!(before.x + before.width < left);
                        let is_seen = before.x + before.width > 0.0;
                        assert!(is_seen || width < NARROW, "{chosen} on {width}");
                    }
                    if chosen < 19 {
                        let after = plan.place(plan.left(chosen + 1), slide, 0.0);
                        assert!(after.x > left + close.width);
                    }
                }
            }
        });
    }

    #[test]
    fn folded_pins_leave_the_place_to_the_last_copies() {
        with_globals(|| {
            for pins in [1, 2, 8, 9, 100] {
                let plan = plan(1160.0, pins + 5, pins).with_pins(pins, false);
                assert_eq!(plan.slide(0.0), 0.0);
                let last = plan.left(pins - 1) + plan.width_of(pins - 1);
                assert!(last <= 72.0 + 26.0 + 0.01, "{pins} pins take {last}");
                assert!((plan.left(pins) - last - 15.0).abs() < 0.01, "{pins}");
                assert_eq!(plan.left(pins + 1) - plan.left(pins), 270.0 + 20.0);
                for card in 1..pins {
                    assert!(plan.left(card) > plan.left(card - 1));
                }
            }
            // The one that is chosen is never folded.
            let plan = plan(1160.0, 8, 2).with_pins(3, false);
            assert!((0..8).all(|card| !plan.is_folded(card)));
        });
    }

    #[test]
    fn fanned_pins_stand_apart_and_never_overlap() {
        with_globals(|| {
            for chosen in 0..8 {
                let plan = plan(1160.0, 8, chosen).with_pins(3, true);
                for card in 1..8 {
                    let gap = plan.left(card) - plan.left(card - 1) - plan.width_of(card - 1);
                    let least = if card == 3 { 15.0 + 22.0 } else { 15.0 };
                    assert!(gap >= least - 0.01, "{card} with {chosen}: {gap}");
                }
                let slide = plan.slide(0.0);
                let raised = plan.place(plan.left(chosen), slide, 1.0);
                assert!(raised.x >= 0.0 && raised.x + raised.width <= 1160.0);
            }
        });
    }

    #[test]
    fn a_low_window_makes_the_cards_lower() {
        with_globals(|| {
            let look = Look::current(300.0);
            let plan = Plan::new(&look, Size::new(500.0, 150.0), 3, 0);
            assert_eq!(plan.size(1.0).height, 150.0);
            assert_eq!(plan.size(0.0).height, 118.0);
        });
    }
}
