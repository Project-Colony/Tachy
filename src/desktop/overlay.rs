//! The hand over the other windows, on the desktops that have the layer-shell
//! protocol. This file alone knows the crate that speaks it.

use crate::app::{App, Message};
use crate::desktop::shortcuts::NAMESPACE;
use iced::Task;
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

/// Shows the hand along the bottom of the screen, this high, until it closes.
pub fn run(
    boot: impl Fn() -> (App, Task<Message>) + 'static,
    height: u32,
) -> iced_exwlshell::Result {
    let hand = iced_exwlshell::layershell::application(boot, NAMESPACE, App::update, App::view)
        .theme(App::theme)
        .style(|app, theme| app.style(theme))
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
