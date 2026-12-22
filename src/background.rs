//! Runs a blocking piece of the engine away from the window, and brings its
//! result back as an iced message.

use iced::Task;
use iced::futures::channel::oneshot;
use std::thread;

/// Starts `work` at once, on a thread of its own.
pub fn run<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Task<T> {
    let (sender, receiver) = oneshot::channel();
    thread::spawn(move || {
        let _ = sender.send(work());
    });
    // An error means that the work panicked: there is no result to show.
    Task::future(receiver).then(|result| result.map_or_else(|_| Task::none(), Task::done))
}
