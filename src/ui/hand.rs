//! The hand: a row of cards, one of which is raised. It follows the raised card
//! with its movement, and says what the pointer does to a card.

use super::faces::{self, Leaf, Part, Pose};
use super::glide::{self, Clock};
use super::look::Look;
use super::plan::Plan;
use colony_ui::{effects_enabled, is_dyslexia_font};
use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, mouse, renderer};
use iced::keyboard::{self, Modifiers};
use iced::time::{Duration, Instant};
use iced::{Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, touch, window};
use std::collections::{HashMap, HashSet};

/// What the user does to a card, by its key: the hand can change before the
/// answer to a click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Touch {
    /// The wheel raises the next card or the one before.
    Step(i32),
    Take {
        card: u64,
        paste: bool,
    },
    Pin(u64),
    Delete(u64),
}

pub struct Hand<'a, Message> {
    leaves: Vec<Leaf<'a>>,
    chosen: usize,
    look: Look,
    on_touch: Box<dyn Fn(Touch) -> Message + 'a>,
    on_shown: Option<Message>,
}

impl<'a, Message> Hand<'a, Message> {
    pub fn new(
        look: &Look,
        leaves: Vec<Leaf<'a>>,
        chosen: usize,
        on_touch: impl Fn(Touch) -> Message + 'a,
    ) -> Self {
        Self {
            chosen: chosen.min(leaves.len().saturating_sub(1)),
            leaves,
            look: *look,
            on_touch: Box::new(on_touch),
            on_shown: None,
        }
    }

    /// Tells once when the cards, with their pictures, are on the screen.
    pub fn on_shown(mut self, message: Message) -> Self {
        self.on_shown = Some(message);
        self
    }

    /// Whether every card on the screen has all that it shows.
    fn is_complete(&self, state: &State, plan: &Plan, area: Rectangle) -> bool {
        let is_coming = |leaf: &Leaf<'_>| {
            matches!(
                leaf.face,
                faces::Face::Picture {
                    picture: faces::Picture::Coming,
                    ..
                }
            )
        };
        let is_seen = |index, leaf: &Leaf<'_>| {
            let pose = state.pose(plan, index, leaf, area);
            pose.is_some_and(|pose| pose.bounds.x < area.x + area.width)
        };
        let mut leaves = self.leaves.iter().enumerate();
        !leaves.any(|(index, leaf)| is_coming(leaf) && is_seen(index, leaf))
    }

    fn plan(&self, area: Size) -> Plan {
        let plan = Plan::new(&self.look, area, self.leaves.len(), self.chosen);
        // The letters of this font are wide, and a step has a sentence to show.
        if is_dyslexia_font() && self.leaves.iter().any(is_step) {
            plan.with_wide_cards()
        } else {
            plan
        }
    }
}

fn is_step(leaf: &Leaf<'_>) -> bool {
    matches!(leaf.face, faces::Face::Step { .. })
}

/// How long a card takes to reach its place.
const LASTS: Duration = Duration::from_millis(160);
/// How far below its place a new card starts, in the design.
const DEPTH: f32 = 34.0;
/// A finger or a touchpad moves this far for one card.
const NOTCH: f32 = 60.0;

/// Where a card is on its way.
#[derive(Debug, Clone, Copy)]
struct Spot {
    left: f32,
    risen: f32,
    hover: f32,
    /// How far below its place it still is.
    below: f32,
}

#[derive(Debug, Default)]
struct State {
    spots: HashMap<u64, Spot>,
    slide: f32,
    clock: Clock,
    /// Nothing is under the pointer before it moves: the hand can open under
    /// it.
    has_moved: bool,
    under: Option<(usize, Part)>,
    pressed: Option<(usize, Part)>,
    wheel: f32,
    modifiers: Modifiers,
    /// The cards were drawn with all that they show.
    is_drawn: bool,
}

impl State {
    fn pose(&self, plan: &Plan, index: usize, leaf: &Leaf<'_>, area: Rectangle) -> Option<Pose> {
        let spot = self.spots.get(&leaf.key)?;
        let place = plan.place(spot.left, self.slide, spot.risen);
        Some(Pose {
            bounds: Rectangle {
                x: area.x + place.x,
                y: area.y + place.y + spot.below,
                ..place
            },
            risen: spot.risen,
            hover: spot.hover,
            under: self
                .under
                .and_then(|(card, part)| (card == index).then_some(part)),
            pressed: self.pressed.is_some() && self.pressed == self.under,
            chosen: index == plan.chosen(),
            words: 0.0,
        })
    }
}

impl<Message> Hand<'_, Message> {
    /// Moves every card a little closer to its place. `false` once they are all
    /// there.
    fn advance(&self, state: &mut State, plan: &Plan, now: Instant) -> bool {
        let part = glide::part(state.clock.tick(now), LASTS);
        let mut moves = false;
        let mut towards = |value: &mut f32, end: f32, close: f32| {
            moves |= glide::step(value, end, part, close);
        };

        let slide = plan.slide(state.slide);
        towards(&mut state.slide, slide, 0.5);
        let under = state.under.map(|(card, _)| card);
        let keys: HashSet<u64> = self.leaves.iter().map(|leaf| leaf.key).collect();
        state.spots.retain(|key, _| keys.contains(key));
        // One that comes before the others pushes them, or it would stand under
        // the first of them until that one has made room.
        if let [first, second, ..] = self.leaves.as_slice()
            && let Some(second) = state.spots.get(&second.key).copied()
        {
            state.spots.entry(first.key).or_insert(Spot {
                left: second.left - plan.left(1),
                risen: 0.0,
                hover: 0.0,
                below: 0.0,
            });
        }
        for (index, leaf) in self.leaves.iter().enumerate() {
            let as_part = |yes: bool| f32::from(u8::from(yes));
            let risen = as_part(index == plan.chosen());
            // The ones on the right come a little later.
            let delay = 1.0 + 0.3 * index.min(12) as f32;
            let spot = state.spots.entry(leaf.key).or_insert(Spot {
                left: plan.left(index),
                risen,
                hover: 0.0,
                below: if effects_enabled() {
                    self.look.px(DEPTH) * delay
                } else {
                    0.0
                },
            });
            towards(&mut spot.left, plan.left(index), 0.5);
            towards(&mut spot.risen, risen, 0.005);
            towards(&mut spot.hover, as_part(under == Some(index)), 0.02);
            towards(&mut spot.below, 0.0, 0.5);
        }
        moves
    }

    fn part_under(
        &self,
        state: &State,
        plan: &Plan,
        area: Rectangle,
        point: Point,
    ) -> Option<(usize, Part)> {
        self.leaves.iter().enumerate().find_map(|(index, leaf)| {
            let pose = state.pose(plan, index, leaf, area)?;
            let part = faces::part_at(&self.look, leaf, &pose, point)?;
            Some((index, part))
        })
    }

    fn touch(&self, (card, part): (usize, Part), modifiers: Modifiers) -> Option<Touch> {
        let leaf = self.leaves.get(card)?;
        if leaf.face.is_outline() {
            return None;
        }
        let card = leaf.key;
        Some(match part {
            Part::Body => Touch::Take {
                card,
                paste: modifiers.shift(),
            },
            Part::Pin => Touch::Pin(card),
            Part::Delete => Touch::Delete(card),
        })
    }
}

impl<Message: Clone> Widget<Message, Theme, Renderer> for Hand<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        _tree: &mut Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::atomic(limits, Length::Fill, Length::Fill)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let area = layout.bounds();
        let plan = self.plan(area.size());
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                let moves = self.advance(state, &plan, *now);
                if state.has_moved {
                    // A card that slides under the pointer counts too.
                    let under = cursor
                        .position()
                        .and_then(|point| self.part_under(state, &plan, area, point));
                    if under != state.under {
                        state.under = under;
                        shell.request_redraw();
                    }
                }
                if let Some(shown) = &self.on_shown
                    && self.is_complete(state, &plan, area)
                {
                    // This frame draws them. They are on the screen at the next.
                    if state.is_drawn {
                        shell.publish(shown.clone());
                    } else {
                        state.is_drawn = true;
                        shell.request_redraw();
                    }
                }
                if moves {
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position })
            | Event::Touch(touch::Event::FingerMoved { position, .. }) => {
                state.has_moved = true;
                let under = self.part_under(state, &plan, area, *position);
                if under != state.under {
                    state.under = under;
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::CursorLeft) => {
                state.under = None;
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. }) => {
                let point = match event {
                    Event::Touch(touch::Event::FingerPressed { position, .. }) => Some(*position),
                    _ => cursor.position(),
                };
                state.under = point.and_then(|point| self.part_under(state, &plan, area, point));
                state.pressed = state.under;
                if state.pressed.is_some() {
                    shell.capture_event();
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. }) => {
                if let Some(pressed) = state.pressed.take() {
                    if state.under == Some(pressed)
                        && let Some(touch) = self.touch(pressed, state.modifiers)
                    {
                        shell.publish((self.on_touch)(touch));
                    }
                    shell.capture_event();
                    shell.request_redraw();
                }
            }
            Event::Touch(touch::Event::FingerLost { .. }) => state.pressed = None,
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                // The wheel of a mouse turns down, a touchpad slides sideways.
                let (x, y) = match delta {
                    mouse::ScrollDelta::Lines { x, y } => (x * NOTCH, y * NOTCH),
                    mouse::ScrollDelta::Pixels { x, y } => (*x, *y),
                };
                state.wheel -= if x.abs() > y.abs() { x } else { y };
                let steps = (state.wheel / NOTCH) as i32;
                state.wheel -= steps as f32 * NOTCH;
                if steps != 0 {
                    shell.publish((self.on_touch)(Touch::Step(steps)));
                }
                shell.capture_event();
            }
            Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                state.modifiers = *modifiers;
            }
            _ => {}
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let area = layout.bounds();
        let plan = self.plan(area.size());
        // One that is alone is always raised, and has more room.
        let is_alone = self.leaves.iter().filter(|leaf| is_step(leaf)).count() == 1;
        let least = plan.size(if is_alone { 1.0 } else { 0.0 });
        let words = faces::words_of_steps(&self.look, &self.leaves, least);
        let pose = |(index, leaf)| {
            let pose = state.pose(&plan, index, leaf, area)?;
            Some((leaf, Pose { words, ..pose }))
        };
        let (raised, others): (Vec<_>, Vec<_>) = self
            .leaves
            .iter()
            .enumerate()
            .filter_map(pose)
            .partition(|(_, pose)| pose.chosen);
        // The raised card is above its neighbours while they make room for it.
        for (leaf, pose) in others.into_iter().chain(raised) {
            faces::draw(renderer, &self.look, leaf, &pose, *viewport);
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let state = tree.state.downcast_ref::<State>();
        let touch = state
            .under
            .and_then(|under| self.touch(under, Modifiers::empty()));
        if touch.is_some() {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }
}

impl<'a, Message: Clone + 'a> From<Hand<'a, Message>> for Element<'a, Message> {
    fn from(hand: Hand<'a, Message>) -> Self {
        Self::new(hand)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::demo::with_globals;

    #[test]
    fn one_that_comes_first_never_covers_the_next() {
        with_globals(|| {
            let look = Look::current(560.0);
            let leaf = |key, face| Leaf {
                key,
                number: None,
                pinned: None,
                face,
                note: String::new(),
                long_note: String::new(),
            };
            let cards = || [1, 2, 3].map(|key| leaf(key, faces::Face::Text("a")));
            let area = Rectangle::with_size(Size::new(1160.0, 222.0));
            let mut state = State::default();
            let mut now = Instant::now();
            let mut frame = |hand: &Hand<'_, ()>, state: &mut State| {
                now += Duration::from_millis(16);
                hand.advance(state, &hand.plan(area.size()), now)
            };
            let before = Hand::new(&look, cards().into(), 1, |_| ());
            while frame(&before, &mut state) {}

            let outline = leaf(9, faces::Face::Ghost(None));
            let leaves = [outline].into_iter().chain(cards()).collect();
            let after = Hand::new(&look, leaves, 2, |_| ());
            let plan = after.plan(area.size());
            let mut frames = 0;
            loop {
                let moves = frame(&after, &mut state);
                let bounds = |index: usize| {
                    let pose = state.pose(&plan, index, &after.leaves[index], area);
                    pose.unwrap().bounds
                };
                let (outline, first) = (bounds(0), bounds(1));
                assert!(outline.x + outline.width <= first.x, "frame {frames}");
                frames += 1;
                if !moves {
                    break;
                }
            }
            assert!(frames > 5, "it moves");
        });
    }
}
