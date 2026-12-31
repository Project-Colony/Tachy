//! The part of the desktop that shows surfaces: one screen, a French keyboard
//! and a pointer. Nothing is drawn. The pixels of each surface are kept for the
//! test to look at.

use super::State;
use std::collections::HashMap;
use std::fs::File;
use std::io::Write;
use std::os::fd::AsFd;
use std::os::unix::fs::FileExt;
use std::sync::Arc;
use wayland_protocols::wp::single_pixel_buffer::v1::server::wp_single_pixel_buffer_manager_v1 as single_pixel;
use wayland_protocols::wp::viewporter::server::{wp_viewport, wp_viewporter};
use wayland_protocols::xdg::shell::server::xdg_wm_base;
use wayland_protocols_wlr::layer_shell::v1::server::zwlr_layer_shell_v1::{self, ZwlrLayerShellV1};
use wayland_protocols_wlr::layer_shell::v1::server::zwlr_layer_surface_v1::{
    self, Anchor, KeyboardInteractivity, ZwlrLayerSurfaceV1,
};
use wayland_server::backend::{ClientId, ObjectId};
use wayland_server::protocol::{
    wl_buffer, wl_callback, wl_compositor, wl_keyboard, wl_output, wl_pointer, wl_region, wl_seat,
    wl_shm, wl_shm_pool, wl_surface, wl_touch,
};
use wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
};

pub const WIDTH: u32 = 1160;
pub const HEIGHT: u32 = 560;

/// Keys by their place, as the kernel numbers them.
pub const ESCAPE: u32 = 1;
pub const SECOND_DIGIT: u32 = 3;
pub const TAB: u32 = 15;
pub const E: u32 = 18;
pub const O: u32 = 24;
pub const R: u32 = 19;
pub const T: u32 = 20;
/// "a" on a French keyboard.
pub const A: u32 = 16;
/// "^", which writes nothing before the next letter. With Shift, "¨".
pub const CIRCUMFLEX: u32 = 26;
pub const ENTER: u32 = 28;
/// "z" on a French keyboard.
pub const Z: u32 = 17;
pub const S: u32 = 31;
pub const H: u32 = 35;
/// Not the one of the number pad.
pub const DELETE: u32 = 111;
pub const D: u32 = 32;
pub const N: u32 = 49;
pub const F2: u32 = 60;
pub const UP: u32 = 103;
pub const RIGHT: u32 = 106;
pub const DOWN: u32 = 108;

/// A key that is held: its place, and what the others are told of it.
type Held = (u32, u32);
pub const SHIFT: Held = (42, 1);
pub const CONTROL: Held = (29, 4);

const KEYMAP: &str = r#"xkb_keymap {
    xkb_keycodes { include "evdev+aliases(azerty)" };
    xkb_types { include "complete" };
    xkb_compat { include "complete" };
    xkb_symbols { include "pc+fr+inet(evdev)" };
};"#;

#[derive(Default)]
pub struct Screen {
    surfaces: HashMap<ObjectId, Shown>,
    keyboards: Vec<wl_keyboard::WlKeyboard>,
    pointers: Vec<wl_pointer::WlPointer>,
    serial: u32,
    /// Gives no size to any surface, as a desktop without a screen.
    pub is_off: bool,
}

/// A surface of the program under test.
#[derive(Default)]
struct Shown {
    role: Option<(ZwlrLayerSurfaceV1, String)>,
    anchor: Option<Anchor>,
    asked: (u32, u32),
    /// What the program was told last.
    given: Option<(u32, u32)>,
    is_exclusive: bool,
    /// The program that has the keyboard through it.
    typist: Option<ClientId>,
    attached: Option<wl_buffer::WlBuffer>,
    frames: Vec<wl_callback::WlCallback>,
    picture: Option<Picture>,
    /// The last one of the size before.
    before: Option<Picture>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    /// Red, green, blue and opacity.
    pub pixels: Vec<u8>,
}

impl Picture {
    /// The rows along the bottom.
    pub fn bottom(&self, rows: u32) -> &[u8] {
        let length = (rows * self.width * 4) as usize;
        &self.pixels[self.pixels.len() - length..]
    }

    pub fn count(&self, color: [u8; 3]) -> usize {
        let pixels = self.pixels.as_chunks::<4>().0.iter();
        pixels.filter(|pixel| pixel[..3] == color).count()
    }
}

enum Content {
    Shared {
        file: Arc<File>,
        offset: u64,
        width: u32,
        height: u32,
        stride: u32,
        has_opacity: bool,
    },
    Pixel([u8; 4]),
}

impl Content {
    fn read(&self) -> Picture {
        match self {
            Self::Pixel(pixel) => Picture {
                width: 1,
                height: 1,
                pixels: pixel.to_vec(),
            },
            Self::Shared {
                file,
                offset,
                width,
                height,
                stride,
                has_opacity,
            } => {
                assert_eq!(*stride, width * 4);
                let mut pixels = vec![0; (stride * height) as usize];
                file.read_exact_at(&mut pixels, *offset).unwrap();
                for pixel in pixels.as_chunks_mut::<4>().0 {
                    pixel.swap(0, 2);
                    if !has_opacity {
                        pixel[3] = 255;
                    }
                }
                Picture {
                    width: *width,
                    height: *height,
                    pixels,
                }
            }
        }
    }
}

pub fn announce(display: &DisplayHandle) {
    display.create_global::<State, wl_compositor::WlCompositor, _>(5, ());
    display.create_global::<State, wl_shm::WlShm, _>(1, ());
    display.create_global::<State, wl_output::WlOutput, _>(4, ());
    display.create_global::<State, xdg_wm_base::XdgWmBase, _>(3, ());
    display.create_global::<State, ZwlrLayerShellV1, _>(4, ());
    display.create_global::<State, wp_viewporter::WpViewporter, _>(1, ());
    display.create_global::<State, single_pixel::WpSinglePixelBufferManagerV1, _>(1, ());
}

impl Screen {
    fn serial(&mut self) -> u32 {
        self.serial += 1;
        self.serial
    }

    fn named(&self, name: &str) -> Option<&Shown> {
        let shown = self.surfaces.values();
        let mut shown =
            shown.filter(|shown| shown.role.as_ref().is_some_and(|role| role.1 == name));
        let first = shown.next()?;
        // The tab of a pile has the name of the hand, and never the keyboard.
        let hand = std::iter::once(first)
            .chain(shown)
            .find(|it| it.is_exclusive);
        hand.or(Some(first))
    }

    pub fn picture(&self, name: &str) -> Option<Picture> {
        self.named(name)?.picture.clone()
    }

    /// The last picture before the size changed.
    pub fn picture_before(&self, name: &str) -> Option<Picture> {
        self.named(name)?.before.clone()
    }

    /// Whether it is held by these sides of the screen, and by no other.
    pub fn is_anchored(&self, name: &str, sides: &[Anchor]) -> bool {
        let sides = sides.iter().fold(Anchor::empty(), |all, side| all | *side);
        self.named(name).and_then(|shown| shown.anchor) == Some(sides)
    }

    /// Whether it takes the keyboard.
    pub fn is_exclusive(&self, name: &str) -> bool {
        self.named(name).is_some_and(|shown| shown.is_exclusive)
    }

    /// Presses a key of the surface that has the keyboard.
    pub fn press(&mut self, key: u32, held: Option<Held>) {
        let owner = self
            .surfaces
            .values()
            .find_map(|shown| shown.typist.clone());
        let keyboards: Vec<_> = self
            .keyboards
            .iter()
            .filter(|it| of(*it, &owner))
            .cloned()
            .collect();
        assert!(!keyboards.is_empty(), "nobody has the keyboard");
        for keyboard in keyboards {
            use wl_keyboard::KeyState::{Pressed, Released};
            let mut say = |key, state| keyboard.key(self.serial(), 0, key, state);
            if let Some((key, mask)) = held {
                say(key, Pressed);
                keyboard.modifiers(0, mask, 0, 0, 0);
            }
            say(key, Pressed);
            say(key, Released);
            if let Some((key, _)) = held {
                say(key, Released);
                keyboard.modifiers(0, 0, 0, 0, 0);
            }
        }
    }

    pub fn click(&mut self, name: &str) {
        let (surface, pointers) = self.pointers_of(name);
        for pointer in pointers {
            use wl_pointer::ButtonState::{Pressed, Released};
            const LEFT: u32 = 0x110;
            pointer.enter(self.serial(), &surface, 20.0, 20.0);
            pointer.button(self.serial(), 0, LEFT, Pressed);
            pointer.button(self.serial(), 0, LEFT, Released);
            pointer.frame();
        }
    }

    /// Moves the pointer this many times over the surface, faster than it can draw.
    pub fn rush(&mut self, name: &str, moves: u16) {
        let (surface, pointers) = self.pointers_of(name);
        for pointer in pointers {
            pointer.enter(self.serial(), &surface, 20.0, 5.0);
            for step in 0..moves {
                pointer.motion(0, 20.0 + f64::from(step % 100), 5.0);
                pointer.frame();
            }
        }
    }

    /// The surface of this name, and the pointers of its program.
    fn pointers_of(&self, name: &str) -> (wl_surface::WlSurface, Vec<wl_pointer::WlPointer>) {
        let surface = self.named(name).and_then(|shown| shown.role.as_ref());
        let surface = surface
            .unwrap()
            .0
            .data::<wl_surface::WlSurface>()
            .unwrap()
            .clone();
        let owner = surface.client().map(|client| client.id());
        let pointers = self.pointers.iter().filter(|it| of(*it, &owner));
        let pointers = pointers.cloned().collect();
        (surface, pointers)
    }

    /// The program has said everything about its surface: it gets a size, or
    /// its pixels are looked at.
    fn commit(&mut self, surface: &wl_surface::WlSurface) {
        let (size_serial, key_serial) = (self.serial(), self.serial());
        let shown = self.surfaces.entry(surface.id()).or_default();
        let fill = |asked: u32, all: u32| if asked == 0 { all } else { asked };
        let size = (fill(shown.asked.0, WIDTH), fill(shown.asked.1, HEIGHT));
        if let Some((role, _)) = &shown.role
            && shown.given != Some(size)
            && !self.is_off
        {
            role.configure(size_serial, size.0, size.1);
            shown.given = Some(size);
        }
        if let Some(buffer) = shown.attached.take() {
            let picture = buffer.data::<Content>().unwrap().read();
            let height = picture.height;
            let last = shown.picture.replace(picture);
            if last.as_ref().is_some_and(|last| last.height != height) {
                shown.before = last;
            }
            buffer.release();
            if shown.is_exclusive && shown.typist.is_none() {
                let owner = surface.client().map(|client| client.id());
                shown.typist = owner.clone();
                for keyboard in self.keyboards.iter().filter(|it| of(*it, &owner)) {
                    keyboard.enter(key_serial, surface, Vec::new());
                    keyboard.modifiers(key_serial, 0, 0, 0, 0);
                }
            }
        }
        let frames = std::mem::take(&mut shown.frames);
        frames.iter().for_each(|frame| frame.done(0));
    }
}

fn of(object: &impl Resource, owner: &Option<ClientId>) -> bool {
    object.client().map(|client| client.id()) == *owner
}

/// What a program gets when it asks for one of these: an object that says
/// nothing first.
macro_rules! quiet_globals {
    ($($global:ty),+ $(,)?) => {
        $(impl GlobalDispatch<$global, ()> for State {
            fn bind(
                _: &mut Self,
                _: &DisplayHandle,
                _: &Client,
                global: New<$global>,
                (): &(),
                init: &mut DataInit<'_, Self>,
            ) {
                init.init(global, ());
            }
        })+
    };
}

quiet_globals!(
    wl_compositor::WlCompositor,
    xdg_wm_base::XdgWmBase,
    ZwlrLayerShellV1,
    wp_viewporter::WpViewporter,
    single_pixel::WpSinglePixelBufferManagerV1,
);

/// Objects whose requests do not matter to the tests.
macro_rules! deaf {
    ($($object:ty: $data:ty),+ $(,)?) => {
        $(impl Dispatch<$object, $data> for State {
            fn request(
                _: &mut Self,
                _: &Client,
                _: &$object,
                _: <$object as Resource>::Request,
                _: &$data,
                _: &DisplayHandle,
                _: &mut DataInit<'_, Self>,
            ) {
            }
        })+
    };
}

deaf!(
    wl_buffer::WlBuffer: Content,
    wl_callback::WlCallback: (),
    wl_keyboard::WlKeyboard: (),
    wl_output::WlOutput: (),
    wl_pointer::WlPointer: (),
    wl_region::WlRegion: (),
    wl_touch::WlTouch: (),
    wp_viewport::WpViewport: (),
    xdg_wm_base::XdgWmBase: (),
);

macro_rules! hears {
    ($object:ty, $data:ty, |$state:ident, $this:ident, $its:ident, $init:ident, $request:ident| $does:expr) => {
        impl Dispatch<$object, $data> for State {
            fn request(
                $state: &mut Self,
                _: &Client,
                $this: &$object,
                $request: <$object as Resource>::Request,
                $its: &$data,
                _: &DisplayHandle,
                $init: &mut DataInit<'_, Self>,
            ) {
                $does
            }
        }
    };
}

impl GlobalDispatch<wl_shm::WlShm, ()> for State {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        shm: New<wl_shm::WlShm>,
        (): &(),
        init: &mut DataInit<'_, Self>,
    ) {
        let shm = init.init(shm, ());
        shm.format(wl_shm::Format::Argb8888);
        shm.format(wl_shm::Format::Xrgb8888);
    }
}

impl GlobalDispatch<wl_output::WlOutput, ()> for State {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        output: New<wl_output::WlOutput>,
        (): &(),
        init: &mut DataInit<'_, Self>,
    ) {
        use wl_output::{Mode, Subpixel, Transform};
        let output = init.init(output, ());
        let (maker, model) = ("Tachy".to_string(), "test".to_string());
        output.geometry(
            0,
            0,
            300,
            145,
            Subpixel::Unknown,
            maker,
            model,
            Transform::Normal,
        );
        output.mode(Mode::Current, WIDTH as i32, HEIGHT as i32, 60_000);
        output.scale(1);
        output.name("TEST-1".to_string());
        output.done();
    }
}

impl GlobalDispatch<wl_seat::WlSeat, ()> for State {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        seat: New<wl_seat::WlSeat>,
        (): &(),
        init: &mut DataInit<'_, Self>,
    ) {
        use wl_seat::Capability;
        let seat = init.init(seat, ());
        seat.capabilities(Capability::Keyboard | Capability::Pointer);
        if seat.version() >= 2 {
            seat.name("seat0".to_string());
        }
    }
}

hears!(
    wl_seat::WlSeat,
    (),
    |state, _seat, _data, init, request| match request {
        wl_seat::Request::GetKeyboard { id } => {
            let keyboard = init.init(id, ());
            let mut keymap = tempfile::tempfile().unwrap();
            keymap.write_all(KEYMAP.as_bytes()).unwrap();
            keymap.write_all(&[0]).unwrap();
            let size = KEYMAP.len() as u32 + 1;
            keyboard.keymap(wl_keyboard::KeymapFormat::XkbV1, keymap.as_fd(), size);
            state.screen.keyboards.push(keyboard);
        }
        wl_seat::Request::GetPointer { id } => state.screen.pointers.push(init.init(id, ())),
        wl_seat::Request::GetTouch { id } => drop(init.init(id, ())),
        _ => {}
    }
);

hears!(
    wl_compositor::WlCompositor,
    (),
    |_state, _this, _data, init, request| match request {
        wl_compositor::Request::CreateSurface { id } => drop(init.init(id, ())),
        wl_compositor::Request::CreateRegion { id } => drop(init.init(id, ())),
        _ => {}
    }
);

impl Dispatch<wl_surface::WlSurface, ()> for State {
    fn request(
        state: &mut Self,
        _: &Client,
        surface: &wl_surface::WlSurface,
        request: wl_surface::Request,
        (): &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        let shown = state.screen.surfaces.entry(surface.id()).or_default();
        match request {
            wl_surface::Request::Attach { buffer, .. } => shown.attached = buffer,
            wl_surface::Request::Frame { callback } => shown.frames.push(init.init(callback, ())),
            wl_surface::Request::Commit => state.screen.commit(surface),
            _ => {}
        }
    }

    /// By the program, or because it has ended.
    fn destroyed(state: &mut Self, _: ClientId, surface: &wl_surface::WlSurface, (): &()) {
        state.screen.surfaces.remove(&surface.id());
    }
}

hears!(wl_shm::WlShm, (), |_state, _this, _data, init, request| {
    if let wl_shm::Request::CreatePool { id, fd, .. } = request {
        init.init(id, Arc::new(File::from(fd)));
    }
});

hears!(
    wl_shm_pool::WlShmPool,
    Arc<File>,
    |_state, _this, file, init, request| {
        if let wl_shm_pool::Request::CreateBuffer {
            id,
            offset,
            width,
            height,
            stride,
            format,
        } = request
        {
            let has_opacity = format == WEnum::Value(wl_shm::Format::Argb8888);
            let content = Content::Shared {
                file: file.clone(),
                offset: offset as u64,
                width: width as u32,
                height: height as u32,
                stride: stride as u32,
                has_opacity,
            };
            init.init(id, content);
        }
    }
);

hears!(
    single_pixel::WpSinglePixelBufferManagerV1,
    (),
    |_state, _this, _data, init, request| {
        if let single_pixel::Request::CreateU32RgbaBuffer { id, r, g, b, a } = request {
            init.init(
                id,
                Content::Pixel([r, g, b, a].map(|part| (part >> 24) as u8)),
            );
        }
    }
);

hears!(
    wp_viewporter::WpViewporter,
    (),
    |_state, _this, _data, init, request| {
        if let wp_viewporter::Request::GetViewport { id, .. } = request {
            init.init(id, ());
        }
    }
);

hears!(
    ZwlrLayerShellV1,
    (),
    |state, _this, _data, init, request| {
        if let zwlr_layer_shell_v1::Request::GetLayerSurface {
            id,
            surface,
            namespace,
            ..
        } = request
        {
            let layer = init.init(id, surface.clone());
            let shown = state.screen.surfaces.entry(surface.id()).or_default();
            shown.role = Some((layer, namespace));
        }
    }
);

hears!(
    ZwlrLayerSurfaceV1,
    wl_surface::WlSurface,
    |state, _this, surface, _init, request| {
        use zwlr_layer_surface_v1::Request;
        let shown = state.screen.surfaces.entry(surface.id()).or_default();
        match request {
            Request::SetSize { width, height } => shown.asked = (width, height),
            Request::SetAnchor {
                anchor: WEnum::Value(anchor),
            } => shown.anchor = Some(anchor),
            Request::SetKeyboardInteractivity {
                keyboard_interactivity: WEnum::Value(wanted),
            } => shown.is_exclusive = wanted == KeyboardInteractivity::Exclusive,
            Request::Destroy => shown.role = None,
            _ => {}
        }
    }
);
