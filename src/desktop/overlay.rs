//! The hand over the other windows, on the desktops that have the layer-shell
//! protocol. This file alone knows the crate that speaks it.

use crate::app::{App, Message, style, theme};
use crate::desktop::shortcuts::NAMESPACE;
use crate::engine::registry::interfaces;
use crate::tab::{self, Tab};
use iced::{Size, Task};
use iced_exwlshell::actions::{ExWlShellCustomAction, ExWlShellCustomActionWithId};
use iced_exwlshell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_exwlshell::settings::{ExWlSettings, LayerShellSettings, LayerSize};

const EDGE: Anchor = Anchor::Bottom.union(Anchor::Left).union(Anchor::Right);

/// iced asks each message whether it is for the desktop.
impl TryFrom<Message> for ExWlShellCustomActionWithId {
    type Error = Message;

    fn try_from(message: Message) -> Result<Self, Message> {
        let Message::Resize(height) = message else {
            return Err(message);
        };
        let size = LayerSize::fill_width(height);
        let change = ExWlShellCustomAction::LayoutChange { anchor: EDGE, size };
        Ok(Self::new(None, change))
    }
}

/// It asks nothing of the desktop.
impl TryFrom<tab::Message> for ExWlShellCustomActionWithId {
    type Error = tab::Message;

    fn try_from(message: tab::Message) -> Result<Self, tab::Message> {
        Err(message)
    }
}

/// Whether this desktop has a place over the windows.
pub fn is_offered() -> bool {
    let interfaces = interfaces().unwrap_or_default();
    interfaces.iter().any(|name| name == "zwlr_layer_shell_v1")
}

/// Shows the tab of the pile in the middle of the bottom edge, until it ends. It
/// has the name of the hand, so that one rule hides both from a shared screen.
pub fn run_tab(
    boot: impl Fn() -> (Tab, Task<tab::Message>) + 'static,
    size: Size,
) -> iced_exwlshell::Result {
    let tab = iced_exwlshell::layershell::application(boot, NAMESPACE, Tab::update, Tab::view)
        .theme(|_: &Tab| theme())
        .style(|_: &Tab, _| style())
        .wl_settings(ExWlSettings {
            layer_settings: LayerShellSettings {
                anchor: Anchor::Bottom,
                layer: Layer::Overlay,
                size: LayerSize::px(size.width.ceil() as u32, size.height.ceil() as u32),
                // Above a bar that is at the bottom.
                exclusive_zone: 0,
                keyboard_interactivity: KeyboardInteractivity::None,
                events_transparent: true,
                ..LayerShellSettings::default()
            },
            ..ExWlSettings::default()
        })
        .default_font(colony_ui::ui_font());
    colony_ui::fonts::BYTES
        .into_iter()
        .fold(tab, |tab, font| tab.font(font))
        .run()
}

/// Shows the hand along the bottom of the screen, this high, until it closes.
pub fn run(
    boot: impl Fn() -> (App, Task<Message>) + 'static,
    height: u32,
) -> iced_exwlshell::Result {
    let hand = iced_exwlshell::layershell::application(boot, NAMESPACE, App::update, App::view)
        .theme(|_: &App| theme())
        .style(|_: &App, _| style())
        .subscription(App::subscription)
        .wl_settings(ExWlSettings {
            layer_settings: LayerShellSettings {
                anchor: EDGE,
                layer: Layer::Overlay,
                size: LayerSize::fill_width(height),
                // Over the bars of the desktop too.
                exclusive_zone: -1,
                keyboard_interactivity: KeyboardInteractivity::Exclusive,
                ..LayerShellSettings::default()
            },
            ..ExWlSettings::default()
        })
        .default_font(colony_ui::ui_font());
    colony_ui::fonts::BYTES
        .into_iter()
        .fold(hand, |hand, font| hand.font(font))
        .run()?;
    // The keyboard goes back to the window below once the desktop has seen that
    // the hand is gone.
    let _ = iced_exwlshell::get_wlconnection().roundtrip();
    Ok(())
}
