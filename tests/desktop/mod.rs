//! A small Wayland desktop, with a clipboard and a screen that nobody sees. It
//! speaks one of the two protocols for the clipboard, or none, and plays the
//! programs that copy: those that answer, and those that do not. Nothing here
//! reaches the desktop of whoever runs the tests.

mod protocols;
pub mod screen;

use protocols::{Device, Source};
use screen::Screen;
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use wayland_server::backend::ClientData;
use wayland_server::protocol::wl_seat::WlSeat;
use wayland_server::{Display, DisplayHandle, ListeningSocket};

/// The name of the socket in the folder of the session.
pub const DISPLAY: &str = "wayland-test";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    Ext,
    Wlr,
    /// GNOME.
    None,
}

/// What a program sends when it is asked for a type.
#[derive(Debug, Clone)]
pub enum Reply {
    Bytes(Vec<u8>),
    /// The same, after a while.
    Slowly(Duration, Vec<u8>),
    /// The start, and then nothing more, without an end.
    Half(Vec<u8>),
    Endless,
    /// Nothing the first time, then this: XWayland does it.
    EmptyAtFirst(Arc<AtomicBool>, Vec<u8>),
}

impl Reply {
    pub fn empty_at_first(bytes: &[u8]) -> Self {
        Self::EmptyAtFirst(Arc::default(), bytes.to_vec())
    }
}

pub type Copy = Vec<(&'static str, Reply)>;

/// What the clipboard holds.
#[derive(Clone)]
enum Selection {
    Empty,
    /// Copied by the test.
    Test(Arc<Copy>),
    /// Offered by the program under test.
    Program(Source),
}

pub struct State {
    display: DisplayHandle,
    selection: Selection,
    devices: Vec<Device>,
    /// The types that were asked for, in order.
    requests: Vec<String>,
    /// The same, for the test that waits for one.
    request_count: usize,
    /// How many times the program under test has offered something.
    offers: usize,
    screen: Screen,
}

#[derive(Clone)]
pub struct Desktop(Arc<Mutex<State>>);

impl Desktop {
    pub fn start(runtime: &Path, protocol: Protocol) -> Self {
        let socket = ListeningSocket::bind_absolute(runtime.join(DISPLAY)).unwrap();
        let mut display = Display::<State>::new().unwrap();
        let globals = display.handle();
        globals.create_global::<State, WlSeat, _>(7, ());
        protocols::announce(&globals, protocol);
        screen::announce(&globals);

        let state = Arc::new(Mutex::new(State {
            display: globals,
            selection: Selection::Empty,
            devices: Vec::new(),
            requests: Vec::new(),
            request_count: 0,
            offers: 0,
            screen: Screen::default(),
        }));
        let shared = state.clone();
        thread::spawn(move || {
            loop {
                while let Some(stream) = socket.accept().unwrap() {
                    display
                        .handle()
                        .insert_client(stream, Arc::new(Anyone))
                        .unwrap();
                }
                let mut state = shared.lock().unwrap();
                display.dispatch_clients(&mut state).unwrap();
                display.flush_clients().unwrap();
                drop(state);
                thread::sleep(Duration::from_millis(1));
            }
        });
        Self(state)
    }

    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap()
    }

    /// Looks at the screen, or does something there.
    pub fn on_screen<T>(&self, does: impl FnOnce(&mut Screen) -> T) -> T {
        does(&mut self.state().screen)
    }

    pub fn copy(&self, copy: Copy) {
        self.state().select(Selection::Test(Arc::new(copy)));
    }

    /// The program that made the copy ends, or empties the clipboard: Hyprland
    /// says the same for both.
    pub fn empty(&self) {
        self.state().select(Selection::Empty);
    }

    /// The program that made the copy of the test ends. What the program under test
    /// offers since stays there.
    pub fn end_the_copy(&self) {
        let mut state = self.state();
        if matches!(state.selection, Selection::Test(_)) {
            state.select(Selection::Empty);
        }
    }

    /// The types that the program under test asked for since the last call.
    pub fn requests(&self) -> Vec<String> {
        std::mem::take(&mut self.state().requests)
    }

    /// How many times something was asked for since the start.
    pub fn request_count(&self) -> usize {
        self.state().request_count
    }

    pub fn offers(&self) -> usize {
        self.state().offers
    }

    /// The types that the program under test offers. `None` when the clipboard
    /// is empty or holds a copy of the test.
    pub fn offered(&self) -> Option<Vec<String>> {
        match &self.state().selection {
            Selection::Program(source) => Some(source.types()),
            _ => None,
        }
    }

    pub fn is_empty(&self) -> bool {
        matches!(self.state().selection, Selection::Empty)
    }

    /// What a program that pastes would get of a plain text, whoever offers it.
    pub fn paste_any(&self) -> Vec<u8> {
        const TEXT: &str = "text/plain;charset=utf-8";
        if let Selection::Test(copy) = &self.state().selection {
            let text = copy.iter().find(|(name, _)| *name == TEXT);
            return match text {
                Some((_, Reply::Bytes(bytes))) => bytes.clone(),
                _ => panic!("no plain text there"),
            };
        }
        self.paste(TEXT)
    }

    /// What a program that pastes would get from the program under test.
    pub fn paste(&self, mime_type: &str) -> Vec<u8> {
        let (mut reader, writer) = std::io::pipe().unwrap();
        match &self.state().selection {
            Selection::Program(source) => source.send(mime_type, &writer),
            _ => panic!("Tachy offers nothing"),
        }
        drop(writer);
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes).unwrap();
        bytes
    }

    /// A program that asks for a type and reads nothing of it, for as long as this
    /// lives.
    pub fn ask_and_never_read(&self, mime_type: &str) -> std::io::PipeReader {
        let (reader, writer) = std::io::pipe().unwrap();
        match &self.state().selection {
            Selection::Program(source) => source.send(mime_type, &writer),
            _ => panic!("Tachy offers nothing"),
        }
        reader
    }
}

impl State {
    fn select(&mut self, selection: Selection) {
        if let Selection::Program(old) = std::mem::replace(&mut self.selection, selection) {
            old.cancelled();
        }
        for device in &self.devices {
            self.tell(device);
        }
    }

    fn tell(&self, device: &Device) {
        let types = match &self.selection {
            Selection::Empty => return device.select(None),
            Selection::Test(copy) => copy.iter().map(|(name, _)| name.to_string()).collect(),
            Selection::Program(source) => source.types(),
        };
        // Whoever has gone is not told.
        if let Some(offer) = device.new_offer(&self.display, self.selection.clone()) {
            types.into_iter().for_each(|name| offer.name(name));
            device.select(Some(&offer));
        }
    }

    /// A request on an offer, which stays that of its own copy.
    fn receive(&mut self, selection: &Selection, mime_type: String, pipe: OwnedFd) {
        self.requests.push(mime_type.clone());
        self.request_count += 1;
        match selection {
            Selection::Program(source) => source.send(&mime_type, &pipe),
            Selection::Test(copy) => {
                let reply = copy.iter().find(|(name, _)| *name == mime_type);
                let reply = reply.map(|(_, reply)| reply.clone());
                let mut pipe = File::from(pipe);
                // A pipe holds little, and its reader may be slow.
                thread::spawn(move || match reply {
                    None => {}
                    Some(Reply::Bytes(bytes)) => drop(pipe.write_all(&bytes)),
                    Some(Reply::Slowly(delay, bytes)) => {
                        thread::sleep(delay);
                        let _ = pipe.write_all(&bytes);
                    }
                    Some(Reply::Half(bytes)) => {
                        let _ = pipe.write_all(&bytes);
                        thread::sleep(Duration::from_secs(60));
                    }
                    Some(Reply::EmptyAtFirst(was_asked, bytes)) => {
                        if was_asked.swap(true, Ordering::Relaxed) {
                            let _ = pipe.write_all(&bytes);
                        }
                    }
                    Some(Reply::Endless) => while pipe.write_all(&[b'x'; 4096]).is_ok() {},
                });
            }
            Selection::Empty => {}
        }
    }
}

struct Anyone;

impl ClientData for Anyone {}

/// Answers for Hyprland: which window has the keyboard, and "ok" to the rest.
pub struct Hyprland {
    pub window: Arc<Mutex<String>>,
    pub orders: Arc<Mutex<Vec<String>>>,
    /// It takes the questions and gives no answer.
    pub is_silent: Arc<AtomicBool>,
    /// There is no window of this address any more.
    pub refuses: Arc<AtomicBool>,
    /// What a window does with a shortcut, and what it had then.
    pub pastes: Arc<Mutex<Option<Paste>>>,
    pub pasted: Arc<Mutex<Vec<String>>>,
}

/// Reads the clipboard, as a window does.
pub type Paste = Box<dyn Fn() -> String + Send>;

pub const INSTANCE: &str = "test-instance";

impl Hyprland {
    pub fn start(runtime: &Path) -> Self {
        let folder: PathBuf = runtime.join("hypr").join(INSTANCE);
        std::fs::create_dir_all(&folder).unwrap();
        // Its process, and the display that it made.
        std::fs::write(folder.join("hyprland.lock"), format!("812\n{DISPLAY}\n")).unwrap();
        let socket = std::os::unix::net::UnixListener::bind(folder.join(".socket.sock")).unwrap();
        let window = Arc::new(Mutex::new("{}".to_string()));
        let orders = Arc::new(Mutex::new(Vec::new()));
        let is_silent = Arc::new(AtomicBool::new(false));
        let (current, log) = (window.clone(), orders.clone());
        let silent = is_silent.clone();
        let refuses = Arc::new(AtomicBool::new(false));
        let pastes: Arc<Mutex<Option<Paste>>> = Arc::default();
        let pasted: Arc<Mutex<Vec<String>>> = Arc::default();
        let (gone, paste, had) = (refuses.clone(), pastes.clone(), pasted.clone());
        thread::spawn(move || {
            let mut left = Vec::new();
            for stream in socket.incoming() {
                let mut stream = stream.unwrap();
                if silent.load(Ordering::Relaxed) {
                    // Open, or that would be an answer.
                    left.push(stream);
                    continue;
                }
                let mut request = [0; 1024];
                let length = stream.read(&mut request).unwrap();
                let request = String::from_utf8_lossy(&request[..length]).into_owned();
                let answer = if request == "j/activewindow" {
                    current.lock().unwrap().clone()
                } else if request == "j/clients" {
                    format!("[{}]", current.lock().unwrap())
                } else if gone.load(Ordering::Relaxed) {
                    "Window not found".to_string()
                } else {
                    log.lock().unwrap().push(request);
                    // The window reads it after Hyprland has answered.
                    let (paste, had) = (paste.clone(), had.clone());
                    thread::spawn(move || {
                        if let Some(paste) = &*paste.lock().unwrap() {
                            let text = paste();
                            had.lock().unwrap().push(text);
                        }
                    });
                    "ok".to_string()
                };
                let _ = stream.write_all(answer.as_bytes());
            }
        });
        Self {
            window,
            orders,
            is_silent,
            refuses,
            pastes,
            pasted,
        }
    }

    pub fn focus(&self, class: &str, pid: u32) {
        *self.window.lock().unwrap() =
            format!(r#"{{"address": "0x55d1f0", "class": "{class}", "pid": {pid}, "title": "t"}}"#);
    }
}
