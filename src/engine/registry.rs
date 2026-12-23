//! The protocols that the Wayland desktop announces.

use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::{Connection, Dispatch, QueueHandle};

/// The names of their interfaces. `None` without a desktop that answers.
pub fn interfaces() -> Option<Vec<String>> {
    struct Registry;

    impl Dispatch<WlRegistry, GlobalListContents> for Registry {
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

    let connection = Connection::connect_to_env().ok()?;
    let (globals, _queue) = registry_queue_init::<Registry>(&connection).ok()?;
    let list = globals.contents().clone_list().into_iter();
    Some(list.map(|global| global.interface).collect())
}
