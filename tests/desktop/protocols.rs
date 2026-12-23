//! `ext-data-control` and `wlr-data-control` say the same with other names. The
//! code for both is written once here.

use super::{Protocol, Selection, State};
use std::os::fd::AsFd;
use std::sync::Mutex;
use wayland_protocols::ext::data_control::v1::server as ext;
use wayland_protocols_wlr::data_control::v1::server as wlr;
use wayland_server::backend::{ClientId, ObjectId};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource};

type Types = Mutex<Vec<String>>;

pub fn announce(display: &DisplayHandle, protocol: Protocol) {
    match protocol {
        Protocol::Ext => {
            display.create_global::<State, ext::ext_data_control_manager_v1::ExtDataControlManagerV1, _>(1, ());
        }
        Protocol::Wlr => {
            display.create_global::<State, wlr::zwlr_data_control_manager_v1::ZwlrDataControlManagerV1, _>(2, ());
        }
        Protocol::None => {}
    }
}

macro_rules! either {
    ($value:expr, $inner:ident => $does:expr) => {
        match $value {
            Self::Ext($inner) => $does,
            Self::Wlr($inner) => $does,
        }
    };
}

pub enum Device {
    Ext(ext::ext_data_control_device_v1::ExtDataControlDeviceV1),
    Wlr(wlr::zwlr_data_control_device_v1::ZwlrDataControlDeviceV1),
}

pub enum Offer {
    Ext(ext::ext_data_control_offer_v1::ExtDataControlOfferV1),
    Wlr(wlr::zwlr_data_control_offer_v1::ZwlrDataControlOfferV1),
}

#[derive(Clone, PartialEq)]
pub enum Source {
    Ext(ext::ext_data_control_source_v1::ExtDataControlSourceV1),
    Wlr(wlr::zwlr_data_control_source_v1::ZwlrDataControlSourceV1),
}

impl Device {
    fn id(&self) -> ObjectId {
        either!(self, device => device.id())
    }

    pub fn new_offer(&self, display: &DisplayHandle, selection: Selection) -> Option<Offer> {
        match self {
            Self::Ext(device) => {
                let client = device.client()?;
                let offer = client.create_resource::<_, _, State>(display, 1, selection);
                device.data_offer(offer.as_ref().ok()?);
                Some(Offer::Ext(offer.ok()?))
            }
            Self::Wlr(device) => {
                let client = device.client()?;
                let offer = client.create_resource::<_, _, State>(display, 1, selection);
                device.data_offer(offer.as_ref().ok()?);
                Some(Offer::Wlr(offer.ok()?))
            }
        }
    }

    pub fn select(&self, offer: Option<&Offer>) {
        match (self, offer) {
            (Self::Ext(device), Some(Offer::Ext(offer))) => device.selection(Some(offer)),
            (Self::Wlr(device), Some(Offer::Wlr(offer))) => device.selection(Some(offer)),
            (Self::Ext(device), None) => device.selection(None),
            (Self::Wlr(device), None) => device.selection(None),
            _ => unreachable!("one protocol at a time"),
        }
    }
}

impl Offer {
    pub fn name(&self, mime_type: String) {
        either!(self, offer => offer.offer(mime_type));
    }
}

impl Source {
    pub fn types(&self) -> Vec<String> {
        either!(self, source => source.data::<Types>().unwrap().lock().unwrap().clone())
    }

    pub fn send(&self, mime_type: &str, pipe: &impl AsFd) {
        either!(self, source => source.send(mime_type.to_string(), pipe.as_fd()));
    }

    pub fn cancelled(&self) {
        either!(self, source => source.cancelled());
    }
}

macro_rules! speak {
    ($side:ident, $protocol:ident, $manager:ident::$Manager:ident, $device:ident::$Device:ident,
     $offer:ident::$Offer:ident, $source:ident::$Source:ident) => {
        impl GlobalDispatch<$protocol::$manager::$Manager, ()> for State {
            fn bind(
                _: &mut Self,
                _: &DisplayHandle,
                _: &Client,
                manager: New<$protocol::$manager::$Manager>,
                (): &(),
                init: &mut DataInit<'_, Self>,
            ) {
                init.init(manager, ());
            }
        }

        impl Dispatch<$protocol::$manager::$Manager, ()> for State {
            fn request(
                state: &mut Self,
                _: &Client,
                _: &$protocol::$manager::$Manager,
                request: $protocol::$manager::Request,
                (): &(),
                _: &DisplayHandle,
                init: &mut DataInit<'_, Self>,
            ) {
                match request {
                    $protocol::$manager::Request::CreateDataSource { id } => {
                        init.init(id, Types::default());
                    }
                    $protocol::$manager::Request::GetDataDevice { id, .. } => {
                        let device = Device::$side(init.init(id, ()));
                        state.tell(&device);
                        state.devices.push(device);
                    }
                    _ => {}
                }
            }
        }

        impl Dispatch<$protocol::$source::$Source, Types> for State {
            fn request(
                _: &mut Self,
                _: &Client,
                _: &$protocol::$source::$Source,
                request: $protocol::$source::Request,
                types: &Types,
                _: &DisplayHandle,
                _: &mut DataInit<'_, Self>,
            ) {
                if let $protocol::$source::Request::Offer { mime_type } = request {
                    types.lock().unwrap().push(mime_type);
                }
            }

            /// A copy disappears with the program that offers it.
            fn destroyed(
                state: &mut Self,
                _: ClientId,
                source: &$protocol::$source::$Source,
                _: &Types,
            ) {
                let gone = Source::$side(source.clone());
                if matches!(&state.selection, Selection::Program(current) if *current == gone) {
                    state.select(Selection::Empty);
                }
            }
        }

        impl Dispatch<$protocol::$device::$Device, ()> for State {
            fn request(
                state: &mut Self,
                _: &Client,
                _: &$protocol::$device::$Device,
                request: $protocol::$device::Request,
                (): &(),
                _: &DisplayHandle,
                _: &mut DataInit<'_, Self>,
            ) {
                if let $protocol::$device::Request::SetSelection { source } = request {
                    state.offers += usize::from(source.is_some());
                    state.select(source.map_or(Selection::Empty, |source| {
                        Selection::Program(Source::$side(source))
                    }));
                }
            }

            fn destroyed(
                state: &mut Self,
                _: ClientId,
                device: &$protocol::$device::$Device,
                (): &(),
            ) {
                let gone = device.id();
                state.devices.retain(|device| device.id() != gone);
            }
        }

        impl Dispatch<$protocol::$offer::$Offer, Selection> for State {
            fn request(
                state: &mut Self,
                _: &Client,
                _: &$protocol::$offer::$Offer,
                request: $protocol::$offer::Request,
                selection: &Selection,
                _: &DisplayHandle,
                _: &mut DataInit<'_, Self>,
            ) {
                if let $protocol::$offer::Request::Receive { mime_type, fd } = request {
                    state.receive(selection, mime_type, fd);
                }
            }
        }
    };
}

speak!(
    Ext,
    ext,
    ext_data_control_manager_v1::ExtDataControlManagerV1,
    ext_data_control_device_v1::ExtDataControlDeviceV1,
    ext_data_control_offer_v1::ExtDataControlOfferV1,
    ext_data_control_source_v1::ExtDataControlSourceV1
);
speak!(
    Wlr,
    wlr,
    zwlr_data_control_manager_v1::ZwlrDataControlManagerV1,
    zwlr_data_control_device_v1::ZwlrDataControlDeviceV1,
    zwlr_data_control_offer_v1::ZwlrDataControlOfferV1,
    zwlr_data_control_source_v1::ZwlrDataControlSourceV1
);
