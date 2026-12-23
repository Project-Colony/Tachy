//! What is behind the hand: a surface over the whole screen that shows nothing.
//! It tells how large this screen is, and that the user clicked beside the hand.
//!
//! The hand cannot do it by itself. The software renderer of iced draws opaque
//! surfaces only, so the hand is no larger than what it shows.

use iced::Size;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::thread;
use std::time::Duration;
use wayland_client::globals::{BindError, GlobalList, GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_buffer::WlBuffer;
use wayland_client::protocol::wl_compositor::WlCompositor;
use wayland_client::protocol::wl_pointer::{self, ButtonState, WlPointer};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::protocol::wl_seat::{self, Capability, WlSeat};
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::protocol::wl_touch::{self, WlTouch};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::wp::single_pixel_buffer::v1::client::wp_single_pixel_buffer_manager_v1::WpSinglePixelBufferManagerV1;
use wayland_protocols::wp::viewporter::client::wp_viewport::WpViewport;
use wayland_protocols::wp::viewporter::client::wp_viewporter::WpViewporter;
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_shell_v1::{
    Layer, ZwlrLayerShellV1,
};
use wayland_protocols_wlr::layer_shell::v1::client::zwlr_layer_surface_v1::{
    self, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1,
};

pub struct Backdrop {
    /// Of the screen on which the desktop opens the hand.
    pub screen: Size,
    /// Says it when the user clicks beside the hand.
    pub clicks: Receiver<()>,
    pub veil: Veil,
}

/// The surface, which goes with this.
pub struct Veil {
    desktop: Connection,
    surface: WlSurface,
    layer: ZwlrLayerSurfaceV1,
}

impl Drop for Veil {
    fn drop(&mut self) {
        self.layer.destroy();
        self.surface.destroy();
        let _ = self.desktop.flush();
    }
}

/// For the desktop to give a size.
const PATIENCE: Duration = Duration::from_secs(2);

impl Backdrop {
    /// `Ok(None)` on a desktop that has no place over the windows, and an error
    /// on one that does not say in time how much there is.
    pub fn open() -> Result<Option<Self>, RecvTimeoutError> {
        let (sender, receiver) = channel();
        // One that comes too late goes with this message.
        thread::spawn(move || {
            let _ = sender.send(Self::ask());
        });
        receiver.recv_timeout(PATIENCE)
    }

    fn ask() -> Option<Self> {
        let desktop = Connection::connect_to_env().ok()?;
        let (globals, mut queue) = registry_queue_init::<Behind>(&desktop).ok()?;
        let handle = queue.handle();
        let shell: ZwlrLayerShellV1 = globals.bind(&handle, 1..=4, ()).ok()?;
        let compositor: WlCompositor = globals.bind(&handle, 1..=4, ()).ok()?;
        let _seat: Result<WlSeat, BindError> = globals.bind(&handle, 1..=5, ());

        let surface = compositor.create_surface(&handle, ());
        let name = concat!(env!("CARGO_PKG_NAME"), "-backdrop").to_string();
        let layer = shell.get_layer_surface(&surface, None, Layer::Top, name, &handle, ());
        layer.set_anchor(Anchor::all());
        // Under the bars of the desktop too: a click there is beside the hand.
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        surface.commit();

        let (clicked, clicks) = channel();
        let mut behind = Behind {
            glass: Glass::new(&globals, &handle, &surface),
            surface: surface.clone(),
            screen: None,
            is_closed: false,
            clicked,
        };
        let veil = Veil {
            desktop,
            surface,
            layer,
        };
        while behind.screen.is_none() {
            queue.blocking_dispatch(&mut behind).ok()?;
            if behind.is_closed {
                return None;
            }
        }
        let screen = behind.screen?;
        thread::spawn(move || while queue.blocking_dispatch(&mut behind).is_ok() {});
        Some(Self {
            screen,
            clicks,
            veil,
        })
    }
}

/// One transparent pixel, as large as the screen.
struct Glass {
    pixel: WlBuffer,
    viewport: WpViewport,
}

impl Glass {
    /// `None` where the desktop cannot do this. The hand then closes with Escape
    /// or its shortcut, and not with a click.
    fn new(
        globals: &GlobalList,
        handle: &QueueHandle<Behind>,
        surface: &WlSurface,
    ) -> Option<Self> {
        let pixels: WpSinglePixelBufferManagerV1 = globals.bind(handle, 1..=1, ()).ok()?;
        let viewporter: WpViewporter = globals.bind(handle, 1..=1, ()).ok()?;
        Some(Self {
            pixel: pixels.create_u32_rgba_buffer(0, 0, 0, 0, handle, ()),
            viewport: viewporter.get_viewport(surface, handle, ()),
        })
    }
}

struct Behind {
    glass: Option<Glass>,
    surface: WlSurface,
    screen: Option<Size>,
    is_closed: bool,
    clicked: Sender<()>,
}

impl Behind {
    fn click(&self) {
        // Nobody listens any more when the hand is closing.
        let _ = self.clicked.send(());
    }
}

impl Dispatch<ZwlrLayerSurfaceV1, ()> for Behind {
    fn event(
        behind: &mut Self,
        layer: &ZwlrLayerSurfaceV1,
        event: zwlr_layer_surface_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            zwlr_layer_surface_v1::Event::Configure {
                serial,
                width,
                height,
            } => {
                layer.ack_configure(serial);
                let size = (i32::try_from(width), i32::try_from(height));
                let (Ok(wide @ 1..), Ok(high @ 1..)) = size else {
                    // A desktop that leaves the size to the program.
                    behind.is_closed = true;
                    return;
                };
                behind.screen = Some(Size::new(wide as f32, high as f32));
                if let Some(glass) = &behind.glass {
                    glass.viewport.set_destination(wide, high);
                    behind.surface.attach(Some(&glass.pixel), 0, 0);
                    behind.surface.commit();
                }
            }
            zwlr_layer_surface_v1::Event::Closed => behind.is_closed = true,
            _ => {}
        }
    }
}

impl Dispatch<WlSeat, ()> for Behind {
    fn event(
        _: &mut Self,
        seat: &WlSeat,
        event: wl_seat::Event,
        (): &(),
        _: &Connection,
        handle: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(has),
        } = event
        {
            if has.contains(Capability::Pointer) {
                seat.get_pointer(handle, ());
            }
            if has.contains(Capability::Touch) {
                seat.get_touch(handle, ());
            }
        }
    }
}

impl Dispatch<WlPointer, ()> for Behind {
    fn event(
        behind: &mut Self,
        _: &WlPointer,
        event: wl_pointer::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_pointer::Event::Button {
            state: WEnum::Value(ButtonState::Pressed),
            ..
        } = event
        {
            behind.click();
        }
    }
}

impl Dispatch<WlTouch, ()> for Behind {
    fn event(
        behind: &mut Self,
        _: &WlTouch,
        event: wl_touch::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_touch::Event::Down { .. } = event {
            behind.click();
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Behind {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

// These say nothing that matters here.
delegate_noop!(Behind: ignore WlCompositor);
delegate_noop!(Behind: ignore WlSurface);
delegate_noop!(Behind: ignore WlBuffer);
delegate_noop!(Behind: ignore ZwlrLayerShellV1);
delegate_noop!(Behind: ignore WpSinglePixelBufferManagerV1);
delegate_noop!(Behind: ignore WpViewporter);
delegate_noop!(Behind: ignore WpViewport);
