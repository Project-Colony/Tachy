//! The hand over the other windows, on the desktops that have the layer-shell
//! protocol. This file alone knows the crate that speaks it.

use crate::app::{App, Message};
use crate::desktop::shortcuts::NAMESPACE;
use iced::Task;
use iced_exwlshell::actions::ExWlShellCustomActionWithId;
use iced_exwlshell::reexport::{Anchor, KeyboardInteractivity, Layer};
use iced_exwlshell::settings::{ExWlSettings, LayerShellSettings, LayerSize};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::{Event, WlRegistry};
use wayland_client::{Connection, Dispatch, QueueHandle};

/// Whether this desktop can show the hand over the other windows.
pub fn is_offered() -> bool {
    let names = || {
        let desktop = Connection::connect_to_env().ok()?;
        let (globals, _queue) = registry_queue_init::<Names>(&desktop).ok()?;
        Some(globals.contents().with_list(|list| {
            list.iter()
                .any(|global| global.interface == "zwlr_layer_shell_v1")
        }))
    };
    names().unwrap_or(false)
}

struct Names;

impl Dispatch<WlRegistry, GlobalListContents> for Names {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

/// iced asks each message whether it is for the desktop. None is.
impl TryFrom<Message> for ExWlShellCustomActionWithId {
    type Error = Message;

    fn try_from(message: Message) -> Result<Self, Message> {
        Err(message)
    }
}

/// Shows the hand until it closes.
pub fn run(boot: impl Fn() -> (App, Task<Message>) + 'static) -> iced_exwlshell::Result {
    let hand = iced_exwlshell::layershell::application(boot, NAMESPACE, App::update, App::view)
        .theme(App::theme)
        .style(|app, theme| app.style(theme))
        .subscription(App::subscription)
        .wl_settings(ExWlSettings {
            // The whole screen, so that a click beside the hand closes it.
            layer_settings: LayerShellSettings {
                anchor: Anchor::all(),
                layer: Layer::Overlay,
                size: LayerSize::FILL,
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
