//! Offers bytes on the clipboard, and remembers when a program asked for them.
//!
//! wl-clipboard-rs offers too, but it never says that somebody reads, and one
//! program that is slow to read holds all the others back.

use std::error::Error;
use std::fs::File;
use std::io::Write;
use std::os::fd::OwnedFd;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::Instant;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::{self, WlSeat};
use wayland_client::{Connection, Dispatch, QueueHandle, event_created_child};
use wayland_protocols::ext::data_control::v1::client as ext;
use wayland_protocols_wlr::data_control::v1::client as wlr;

/// When a program asked last for what Tachy offers.
#[derive(Debug, Clone, Default)]
pub struct Asked(Arc<Mutex<Option<Instant>>>);

impl Asked {
    pub fn last(&self) -> Option<Instant> {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn now(&self) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
    }
}

/// Takes the clipboard, and answers on a thread of its own until something else is
/// copied. Each type comes with its bytes.
pub fn offer(types: Vec<(String, Vec<u8>)>, asked: &Asked) -> Result<(), Box<dyn Error>> {
    let desktop = Connection::connect_to_env()?;
    let (globals, mut queue) = registry_queue_init::<Offer>(&desktop)?;
    let handle = queue.handle();
    let types = types
        .into_iter()
        .map(|(name, bytes)| (name, Arc::from(bytes)));
    let mut offer = Offer {
        types: types.collect(),
        asked: asked.clone(),
        left: 0,
    };
    let seats: Vec<WlSeat> = globals.contents().with_list(|list| {
        let seats = list.iter().filter(|global| global.interface == "wl_seat");
        seats
            .map(|seat| globals.registry().bind(seat.name, 1, &handle, ()))
            .collect()
    });
    if let Ok(manager) = globals.bind(&handle, 1..=1, ()) {
        offer.take_with_ext(&manager, &seats, &handle);
    } else {
        offer.take_with_wlr(&globals.bind(&handle, 1..=1, ())?, &seats, &handle);
    }
    desktop.flush()?;
    thread::Builder::new().spawn(move || {
        while offer.left > 0 {
            if let Err(error) = queue.blocking_dispatch(&mut offer) {
                tracing::warn!("a card is not offered any more: {error}");
                return;
            }
        }
    })?;
    Ok(())
}

struct Offer {
    types: Vec<(String, Arc<[u8]>)>,
    asked: Asked,
    /// On how many seats nothing took its place yet.
    left: usize,
}

impl Offer {
    fn send(&self, name: &str, pipe: OwnedFd) {
        let Some((_, bytes)) = self.types.iter().find(|(offered, _)| offered == name) else {
            return;
        };
        self.asked.now();
        let bytes = bytes.clone();
        // A program can read as slowly as it wants, or never.
        let sent = thread::Builder::new().spawn(move || {
            // One that does not wait would take the first bytes only.
            let _ = rustix::io::ioctl_fionbio(&pipe, false);
            // It can have seen enough before the end.
            let _ = File::from(pipe).write_all(&bytes);
        });
        if let Err(error) = sent {
            tracing::warn!("a program does not get a card: {error}");
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Offer {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlSeat, ()> for Offer {
    fn event(
        _: &mut Self,
        _: &WlSeat,
        _: wl_seat::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

/// The two protocols say the same with other names.
macro_rules! speak {
    ($take:ident, $protocol:ident, $manager:ident::$Manager:ident, $device:ident::$Device:ident,
     $offer:ident::$Offer:ident, $source:ident::$Source:ident) => {
        impl Offer {
            fn $take(
                &mut self,
                manager: &$protocol::$manager::$Manager,
                seats: &[WlSeat],
                handle: &QueueHandle<Self>,
            ) {
                for seat in seats {
                    let source = manager.create_data_source(handle, ());
                    for (name, _) in &self.types {
                        source.offer(name.clone());
                    }
                    let device = manager.get_data_device(seat, handle, ());
                    device.set_selection(Some(&source));
                    self.left += 1;
                }
            }
        }

        impl Dispatch<$protocol::$manager::$Manager, ()> for Offer {
            fn event(
                _: &mut Self,
                _: &$protocol::$manager::$Manager,
                _: $protocol::$manager::Event,
                (): &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }

        impl Dispatch<$protocol::$source::$Source, ()> for Offer {
            fn event(
                offer: &mut Self,
                source: &$protocol::$source::$Source,
                event: $protocol::$source::Event,
                (): &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                match event {
                    $protocol::$source::Event::Send { mime_type, fd } => {
                        offer.send(&mime_type, fd);
                    }
                    $protocol::$source::Event::Cancelled => {
                        source.destroy();
                        offer.left = offer.left.saturating_sub(1);
                    }
                    _ => {}
                }
            }
        }

        // What the others copy is for the thread that follows the clipboard.
        impl Dispatch<$protocol::$device::$Device, ()> for Offer {
            fn event(
                _: &mut Self,
                _: &$protocol::$device::$Device,
                event: $protocol::$device::Event,
                (): &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                if let $protocol::$device::Event::DataOffer { id } = event {
                    id.destroy();
                }
            }

            event_created_child!(Offer, $protocol::$device::$Device, [
                $protocol::$device::EVT_DATA_OFFER_OPCODE => ($protocol::$offer::$Offer, ()),
            ]);
        }

        impl Dispatch<$protocol::$offer::$Offer, ()> for Offer {
            fn event(
                _: &mut Self,
                _: &$protocol::$offer::$Offer,
                _: $protocol::$offer::Event,
                (): &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }
        }
    };
}

speak!(
    take_with_ext,
    ext,
    ext_data_control_manager_v1::ExtDataControlManagerV1,
    ext_data_control_device_v1::ExtDataControlDeviceV1,
    ext_data_control_offer_v1::ExtDataControlOfferV1,
    ext_data_control_source_v1::ExtDataControlSourceV1
);
speak!(
    take_with_wlr,
    wlr,
    zwlr_data_control_manager_v1::ZwlrDataControlManagerV1,
    zwlr_data_control_device_v1::ZwlrDataControlDeviceV1,
    zwlr_data_control_offer_v1::ZwlrDataControlOfferV1,
    zwlr_data_control_source_v1::ZwlrDataControlSourceV1
);
