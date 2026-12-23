//! Runs a blocking piece of the engine away from the window, and brings its
//! result back as an iced message.

use iced::Task;
use iced::futures::channel::oneshot;
use std::thread;

/// Does `work` on a thread of its own, once iced runs the task. A task that is
/// dropped does nothing, which is what lets the tests press every button.
pub fn run<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Task<T> {
    let result = async {
        let (sender, receiver) = oneshot::channel();
        thread::spawn(move || {
            let _ = sender.send(work());
        });
        receiver.await
    };
    // An error means that the work panicked: there is no result to show.
    Task::future(result).then(|result| result.map_or_else(|_| Task::none(), Task::done))
}
