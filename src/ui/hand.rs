//! The hand: a line of words over a row of cards, one of which is raised. It
//! follows the raised card with its movement, and says what the pointer does to a
//! card. Seen from close, the raised card grows from its place over the others,
//! and the line goes up with its top.

use super::faces::{self, Leaf, Part, Pose};
use super::glide::{self, Clock};
use super::look::Look;
use super::plan::{self, Plan};
use crate::engine::search::Query;
use colony_ui::{effects_enabled, is_dyslexia_font};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{Quad, Renderer as _};
use iced::advanced::widget::{Operation, Tree, tree};
use iced::advanced::{Clipboard, Shell, Widget, mouse, overlay, renderer};
use iced::keyboard::{self, Modifiers};
use iced::time::{Duration, Instant};
use iced::widget::space;
use iced::{
    Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Vector, border, touch,
    window,
};
use std::collections::{HashMap, HashSet};

/// What the user does to a card, by its key: the hand can change before the
/// answer to a click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Touch {
    /// The wheel raises the next card or the one before.
    Step(i32),
    Take {
        card: u64,
        shift: bool,
    },
    Pin(u64),
    Delete(u64),
    /// Brings the card closer, or puts it back.
    Look(u64),
    /// Lifts the card to take it with others, or puts it back.
    Lift(u64),
    /// Raises a card of which only the edge shows.
    Raise(u64),
}

/// Where the parts of the hand are, in the whole of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Room {
    /// Above the cards, for the line of words.
    pub over: f32,
    pub under: f32,
    /// The cards stand along the bottom, and not under the words, when there is
    /// more room than they need.
    pub is_at_the_bottom: bool,
}

pub struct Hand<'a, Message> {
    leaves: Vec<Leaf<'a>>,
    chosen: usize,
    /// How many of the first cards are pinned, and whether they are fanned.
    pins: usize,
    fanned: bool,
    look: Look,
    query: Query,
    room: Room,
    /// The line of words, then what the raised card shows from close.
    parts: [Element<'a, Message>; 2],
    /// The raised card is seen from close.
    is_close: bool,
    /// There is something to show in it by now.
    has_content: bool,
    on_touch: Box<dyn Fn(Touch) -> Message + 'a>,
    on_shown: Option<Message>,
    on_lowered: Option<Message>,
}

const WORDS: usize = 0;
const CONTENT: usize = 1;

impl<'a, Message: 'a> Hand<'a, Message> {
    pub fn new(
        look: &Look,
        words: impl Into<Element<'a, Message>>,
        room: Room,
        leaves: Vec<Leaf<'a>>,
        chosen: usize,
        on_touch: impl Fn(Touch) -> Message + 'a,
    ) -> Self {
        Self {
            chosen: chosen.min(leaves.len().saturating_sub(1)),
            leaves,
            pins: 0,
            fanned: false,
            look: *look,
            query: Query::default(),
            room,
            parts: [words.into(), space().into()],
            is_close: false,
            has_content: false,
            on_touch: Box::new(on_touch),
            on_shown: None,
            on_lowered: None,
        }
    }

    /// The first cards are pinned. They show their edges only, unless they are
    /// `fanned` or one of them is raised.
    pub fn with_pins(mut self, pins: usize, fanned: bool) -> Self {
        self.pins = pins;
        self.fanned = fanned;
        self
    }

    /// What the raised card shows from close. Without it, it shows what it did,
    /// only larger.
    pub fn with_content(mut self, content: Element<'a, Message>) -> Self {
        self.has_content = true;
        self.parts[CONTENT] = content;
        self
    }

    /// Brings the raised card closer.
    pub fn seen_from_close(mut self) -> Self {
        self.is_close = true;
        self
    }

    /// Tells once when no card is close any more.
    pub fn on_lowered(mut self, message: Message) -> Self {
        self.on_lowered = Some(message);
        self
    }

    /// Marks on the cards what was searched for.
    pub fn searched(mut self, query: &Query) -> Self {
        self.query = query.clone();
        self
    }

    /// Tells once when the cards, with their pictures, are on the screen.
    pub fn on_shown(mut self, message: Message) -> Self {
        self.on_shown = Some(message);
        self
    }

    /// The part of the whole where the cards are, and where the row starts in it.
    fn area(&self, whole: Rectangle) -> (Rectangle, f32) {
        let height = whole.height - self.room.over - self.room.under;
        let area = Rectangle {
            y: whole.y + self.room.over,
            height: height.max(1.0),
            ..whole
        };
        let row = plan::height(&self.look).min(area.height);
        let top = if self.room.is_at_the_bottom {
            area.height - row
        } else {
            0.0
        };
        (area, top)
    }

    /// The part of a card for its content, above its last line.
    fn for_content(&self, card: Rectangle) -> Rectangle {
        let inside = card.shrink(EDGE);
        let last_line = self.look.px(faces::LAST_LINE);
        Rectangle {
            height: (inside.height - last_line).max(0.0),
            ..inside
        }
    }

    /// Whether every card on the screen has all that it shows.
    fn is_complete(&self, state: &State, plan: &Plan, area: (Rectangle, f32)) -> bool {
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
            let pose = self.pose(state, plan, index, leaf, area);
            pose.is_some_and(|pose| pose.bounds.x < area.0.x + area.0.width)
        };
        let mut leaves = self.leaves.iter().enumerate();
        !leaves.any(|(index, leaf)| is_coming(leaf) && is_seen(index, leaf))
    }

    fn plan(&self, area: Size) -> Plan {
        let row = plan::height(&self.look).min(area.height);
        let row = Size::new(area.width, row);
        let plan = Plan::new(&self.look, row, self.leaves.len(), self.chosen);
        let mut plan = plan.with_pins(self.pins, self.fanned);
        if self.is_close {
            plan = plan.with_close_card(plan::closest(&self.look, area.width, area.height));
        }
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
/// How far a card that is about to go stands out of the row.
const PULLED: f32 = 10.0;
/// The same for one that is lifted.
const LIFTED: f32 = 13.0;
/// A finger or a touchpad moves this far for one card.
const NOTCH: f32 = 60.0;

/// Where a card is on its way.
#[derive(Debug, Clone, Copy)]
struct Spot {
    left: f32,
    risen: f32,
    /// How close it is, from 0 to 1.
    grown: f32,
    hover: f32,
    /// How far below its place it still is.
    below: f32,
    /// From 0 to 1: only its edge shows.
    folded: f32,
    /// From 0 to 1: it is about to go.
    going: f32,
    /// From 0 to 1: it is taken with others.
    lifted: f32,
}

#[derive(Debug, Default)]
struct State {
    spots: HashMap<u64, Spot>,
    slide: f32,
    /// How far up the line of words is, from 0 to 1.
    lifted: f32,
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
    /// Whether nothing is close, nor on its way.
    fn is_low(&self) -> bool {
        self.lifted == 0.0 && self.spots.values().all(|spot| spot.grown == 0.0)
    }
}

/// The edge of the raised card, which its content leaves free.
const EDGE: f32 = 2.0;

/// The content of the card shows from this much on, under a veil that lifts.
const UNVEILS: f32 = 0.5;

impl<'a, Message: 'a> Hand<'a, Message> {
    fn pose(
        &self,
        state: &State,
        plan: &Plan,
        index: usize,
        leaf: &Leaf<'_>,
        (area, row): (Rectangle, f32),
    ) -> Option<Pose> {
        let spot = state.spots.get(&leaf.key)?;
        let place = plan.place(spot.left, state.slide, spot.risen);
        let close = plan::closest(&self.look, area.width, area.height);
        let between = |far: f32, near: f32| far + (near - far) * spot.grown;
        let is_chosen = index == plan.chosen();
        let pulled = (PULLED * spot.going).max(LIFTED * spot.lifted);
        let pulled = self.look.px(pulled) * (1.0 - spot.risen);
        let bounds = Rectangle {
            x: area.x + place.x,
            y: area.y + between(row + place.y, 0.0) + spot.below - pulled,
            width: between(place.width, close.width),
            height: between(place.height, close.height),
        };
        Some(Pose {
            shown: Rectangle {
                width: plan.shown(bounds.width, spot.folded),
                ..bounds
            },
            bounds,
            folded: spot.folded,
            going: spot.going,
            lifted: spot.lifted,
            is_left_out: !self.is_close
                && !leaf.is_lifted
                && self.leaves.iter().any(|leaf| leaf.is_lifted),
            stack: (index + 1 == self.pins).then_some(self.pins),
            risen: spot.risen,
            grown: spot.grown,
            is_covered: is_chosen && self.has_content && spot.grown > UNVEILS,
            hover: spot.hover,
            under: state
                .under
                .and_then(|(card, part)| (card == index).then_some(part)),
            pressed: state.pressed.is_some() && state.pressed == state.under,
            chosen: is_chosen,
            words: 0.0,
        })
    }
}

impl<'a, Message: 'a> Hand<'a, Message> {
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
        let as_part = |yes: bool| f32::from(u8::from(yes));
        towards(&mut state.lifted, as_part(self.is_close), 0.002);
        let under = state.under.map(|(card, _)| card);
        let keys: HashSet<u64> = self.leaves.iter().map(|leaf| leaf.key).collect();
        state.spots.retain(|key, _| keys.contains(key));
        // One that comes before the others pushes them, or it would stand under
        // the first of them until that one has made room. It comes from behind the
        // pinned cards, if there are any.
        if let [first, second, ..] = &self.leaves[self.pins.min(self.leaves.len())..]
            && let Some(second) = state.spots.get(&second.key).copied()
        {
            state.spots.entry(first.key).or_insert(Spot {
                left: second.left - (plan.left(self.pins + 1) - plan.left(self.pins)),
                risen: 0.0,
                grown: 0.0,
                hover: 0.0,
                below: 0.0,
                folded: 0.0,
                going: 0.0,
                lifted: 0.0,
            });
        }
        for (index, leaf) in self.leaves.iter().enumerate() {
            let risen = as_part(index == plan.chosen());
            // The ones on the right come a little later.
            let delay = 1.0 + 0.3 * index.min(12) as f32;
            let spot = state.spots.entry(leaf.key).or_insert(Spot {
                left: plan.left(index),
                risen,
                grown: 0.0,
                hover: 0.0,
                below: if effects_enabled() {
                    self.look.px(DEPTH) * delay
                } else {
                    0.0
                },
                folded: as_part(plan.is_folded(index)),
                going: 0.0,
                lifted: 0.0,
            });
            towards(&mut spot.folded, as_part(plan.is_folded(index)), 0.005);
            towards(&mut spot.going, as_part(leaf.is_going), 0.01);
            towards(&mut spot.lifted, as_part(leaf.is_lifted), 0.01);
            towards(&mut spot.left, plan.left(index), 0.5);
            towards(&mut spot.risen, risen, 0.005);
            towards(&mut spot.grown, risen * as_part(self.is_close), 0.002);
            towards(&mut spot.hover, as_part(under == Some(index)), 0.02);
            towards(&mut spot.below, 0.0, 0.5);
        }
        moves
    }

    fn part_under(
        &self,
        state: &State,
        plan: &Plan,
        area: (Rectangle, f32),
        point: Point,
    ) -> Option<(usize, Part)> {
        // The edge of a pinned card is over that of the one before.
        let pins = (0..self.pins).rev();
        pins.chain(self.pins..self.leaves.len()).find_map(|index| {
            let leaf = self.leaves.get(index)?;
            let pose = self.pose(state, plan, index, leaf, area)?;
            let part = faces::part_at(&self.look, leaf, &pose, point)?;
            Some((index, part))
        })
    }

    fn touch(&self, (card, part): (usize, Part), modifiers: Modifiers) -> Option<Touch> {
        let leaf = self.leaves.get(card)?;
        if leaf.face.is_outline() {
            return None;
        }
        if card < self.pins && !self.fanned && self.chosen >= self.pins {
            // Nobody can tell yet what it is.
            return Some(Touch::Raise(leaf.key));
        }
        let is_close = self.is_close && card == self.chosen;
        let card = leaf.key;
        Some(match part {
            // A click in a text or on a picture is not a choice.
            Part::Body if is_close => return None,
            Part::Look => Touch::Look(card),
            Part::Body if modifiers.command() && leaf.pinned.is_some() => Touch::Lift(card),
            Part::Body => Touch::Take {
                card,
                shift: modifiers.shift(),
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

    fn children(&self) -> Vec<Tree> {
        self.parts.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.parts);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let size = limits.max();
        let (area, row) = self.area(Rectangle::with_size(size));
        let plan = self.plan(area.size());
        let state = tree.state.downcast_ref::<State>();
        let lifted = state.lifted;
        let raised = self.leaves.get(self.chosen);
        let raised =
            raised.and_then(|leaf| self.pose(state, &plan, self.chosen, leaf, (area, row)));
        // It has its size from the start, so that no line of it wraps on the way.
        let close = plan::closest(&self.look, area.width, area.height);
        let within = |size: Size| layout::Limits::new(Size::ZERO, size);

        let [words, content] = &mut self.parts;
        let words = words.as_widget_mut().layout(
            &mut tree.children[WORDS],
            renderer,
            &within(Size::new(size.width, self.room.over)),
        );
        let content =
            content
                .as_widget_mut()
                .layout(&mut tree.children[CONTENT], renderer, &within(close));
        let corner = raised.map_or(area.position(), |raised| raised.bounds.position());
        layout::Node::with_children(
            size,
            vec![
                words.move_to(Point::new(0.0, row * (1.0 - lifted))),
                content.move_to(corner),
            ],
        )
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        operation.container(None, layout.bounds());
        operation.traverse(&mut |operation| {
            let parts = self.parts.iter_mut().zip(&mut tree.children);
            for ((part, tree), layout) in parts.zip(layout.children()) {
                part.as_widget_mut()
                    .operate(tree, layout, renderer, operation);
            }
        });
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let whole = layout.bounds();
        let cards = self.area(whole);
        let area = cards.0;
        let plan = self.plan(area.size());
        let grown = {
            let state = tree.state.downcast_ref::<State>();
            let raised = self.leaves.get(self.chosen);
            raised.map_or(0.0, |leaf| {
                state.spots.get(&leaf.key).map_or(0.0, |it| it.grown)
            })
        };
        // What is on its way cannot be hit yet.
        let is_there = self.has_content && grown > 0.9;
        let parts = self.parts.iter_mut().zip(&mut tree.children);
        for (index, ((part, tree), layout)) in parts.zip(layout.children()).enumerate() {
            let is_pointer = matches!(event, Event::Mouse(_) | Event::Touch(_));
            if index == CONTENT && !is_there && is_pointer {
                continue;
            }
            let cursor = if index == CONTENT && !is_there {
                mouse::Cursor::Unavailable
            } else {
                cursor
            };
            part.as_widget_mut().update(
                tree, event, layout, cursor, renderer, clipboard, shell, viewport,
            );
        }
        if shell.is_event_captured() {
            return;
        }
        let state = tree.state.downcast_mut::<State>();
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                let was_low = state.is_low();
                let moves = self.advance(state, &plan, *now);
                if !(was_low && state.is_low()) {
                    // The words and the content move with the card.
                    shell.invalidate_layout();
                }
                if let Some(lowered) = &self.on_lowered
                    && state.is_low()
                    && !moves
                {
                    shell.publish(lowered.clone());
                }
                if state.has_moved {
                    // A card that slides under the pointer counts too.
                    let under = cursor
                        .position()
                        .and_then(|point| self.part_under(state, &plan, cards, point));
                    if under != state.under {
                        state.under = under;
                        shell.request_redraw();
                    }
                }
                if let Some(shown) = &self.on_shown
                    && self.is_complete(state, &plan, cards)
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
                let under = self.part_under(state, &plan, cards, *position);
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
                state.under = point.and_then(|point| self.part_under(state, &plan, cards, point));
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
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)) => {
                let point = cursor.position();
                let under = point.and_then(|point| self.part_under(state, &plan, cards, point));
                if let Some(leaf) = under.and_then(|(card, _)| self.leaves.get(card))
                    && !leaf.face.is_outline()
                {
                    shell.publish((self.on_touch)(Touch::Look(leaf.key)));
                    shell.capture_event();
                }
            }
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
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let whole = layout.bounds();
        let cards = self.area(whole);
        let plan = self.plan(cards.0.size());
        // Nothing of the cards shows above their place, which the window or the
        // line of words has.
        let Some(seen) = whole.intersection(viewport) else {
            return;
        };
        // One that is alone is always raised, and has more room.
        let is_alone = self.leaves.iter().filter(|leaf| is_step(leaf)).count() == 1;
        let least = plan.size(if is_alone { 1.0 } else { 0.0 });
        let words = faces::words_of_steps(&self.look, &self.leaves, least);
        let pose = |(index, leaf)| {
            let pose = self.pose(state, &plan, index, leaf, cards)?;
            Some((leaf, Pose { words, ..pose }))
        };
        // The pinned cards are above the others, which come from behind them.
        let leaves = self.leaves.iter().enumerate();
        let pins = leaves.clone().take(self.pins);
        let (raised, others): (Vec<_>, Vec<_>) = leaves
            .skip(self.pins)
            .chain(pins)
            .filter_map(pose)
            .partition(|(_, pose)| pose.chosen);
        // The raised card is above its neighbours while they make room for it.
        for (leaf, pose) in others.iter().chain(&raised) {
            faces::draw(renderer, &self.look, leaf, pose, &self.query, seen);
        }

        let mut places = layout.children();
        let draw = |part: usize, layout, clip: Rectangle, renderer: &mut Renderer| {
            self.parts[part].as_widget().draw(
                &tree.children[part],
                renderer,
                theme,
                style,
                layout,
                cursor,
                &clip,
            );
        };
        if let Some(place) = places.next() {
            renderer.with_layer(seen, |renderer| draw(WORDS, place, seen, renderer));
        }
        if let Some((_, pose)) = raised.first()
            && let Some(place) = places.next()
            && let Some(clip) = self.for_content(pose.bounds).intersection(&seen)
            && pose.is_covered
        {
            renderer.with_layer(clip, |renderer| draw(CONTENT, place, clip, renderer));
            let veil = 1.0 - (pose.grown - UNVEILS) / (1.0 - UNVEILS);
            if veil > 0.01 {
                let quad = Quad {
                    bounds: clip,
                    border: border::rounded(self.look.px(12.0)),
                    ..Quad::default()
                };
                let color = Color {
                    a: veil,
                    ..self.look.raised
                };
                renderer.with_layer(clip, |renderer| renderer.fill_quad(quad, color));
            }
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let parts = self.parts.iter().zip(&tree.children).zip(layout.children());
        for (index, ((part, tree), layout)) in parts.enumerate() {
            if index == CONTENT && !self.has_content {
                continue;
            }
            let part = part.as_widget();
            let over = part.mouse_interaction(tree, layout, cursor, viewport, renderer);
            if over != mouse::Interaction::None {
                return over;
            }
        }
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

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        overlay::from_children(
            &mut self.parts,
            tree,
            layout,
            renderer,
            viewport,
            translation,
        )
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
                has_own_title: false,
                has_own_note: false,
                name: None,
                is_going: false,
                is_formatted: false,
                is_lifted: false,
            };
            let cards = || [1, 2, 3].map(|key| leaf(key, faces::Face::Text("a")));
            let area = Rectangle::with_size(Size::new(1160.0, 222.0));
            let mut state = State::default();
            let mut now = Instant::now();
            let mut frame = |hand: &Hand<'_, ()>, state: &mut State| {
                now += Duration::from_millis(16);
                hand.advance(state, &hand.plan(area.size()), now)
            };
            let room = Room {
                over: 0.0,
                under: 0.0,
                is_at_the_bottom: true,
            };
            let hand = |leaves, chosen| Hand::new(&look, space(), room, leaves, chosen, |_| ());
            let before = hand(cards().into(), 1);
            while frame(&before, &mut state) {}

            let outline = leaf(9, faces::Face::Ghost(None));
            let leaves = [outline].into_iter().chain(cards()).collect();
            let after = hand(leaves, 2);
            let plan = after.plan(area.size());
            let mut frames = 0;
            loop {
                let moves = frame(&after, &mut state);
                let bounds = |index: usize| {
                    let pose = after.pose(&state, &plan, index, &after.leaves[index], (area, 0.0));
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
