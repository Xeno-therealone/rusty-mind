//! Keeps one copy of the app running, and forwards later launches to it.

use std::sync::{atomic::{AtomicBool, Ordering}, Mutex};
use std::thread;

use iced::futures::channel::mpsc;
use iced::{stream, Subscription};
use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateMutexW, SetEvent, WaitForSingleObject, INFINITE,
};

const MUTEX_NAME: &str = "Local\\RustyMind.Instance";
const EVENT_NAME: &str = "Local\\RustyMind.Activate";
const WAIT_OBJECT_0: u32 = 0;

static SINK: Mutex<Option<mpsc::Sender<()>>> = Mutex::new(None);
static STARTED: AtomicBool = AtomicBool::new(false);

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// True when this process is the only copy running. When it isn't, the copy
/// that is gets told to show itself, and this process should exit.
pub fn claim() -> bool {
    let name = wide(MUTEX_NAME);
    let mutex = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };

    if mutex.is_null() {
        // Cannot tell; starting normally beats refusing to run.
        return true;
    }

    if unsafe { GetLastError() } != ERROR_ALREADY_EXISTS {
        // Deliberately leaked: it must live as long as the process, and the
        // OS releases the mutex when the process ends.
        return true;
    }

    let event_name = wide(EVENT_NAME);
    let event = unsafe { CreateEventW(std::ptr::null(), 0, 0, event_name.as_ptr()) };

    if !event.is_null() {
        unsafe {
            SetEvent(event);
        }
    }

    false
}

/// Emits once per extra launch while the app runs.
pub fn listen() -> Subscription<()> {
    Subscription::run(stream_of_launches)
}

fn stream_of_launches() -> impl iced::futures::Stream<Item = ()> {
    stream::channel(4, async move |sender| {
        if let Ok(mut sink) = SINK.lock() {
            *sink = Some(sender.clone());
        }

        // The thread reads SINK, so its copy of the sender would only keep the
        // slot alive; drop it here.
        drop(sender);

        if !STARTED.swap(true, Ordering::SeqCst) {
            thread::spawn(move || {
                let name = wide(EVENT_NAME);
                let event =
                    unsafe { CreateEventW(std::ptr::null(), 0, 0, name.as_ptr()) };

                if event.is_null() {
                    return;
                }

                loop {
                    let waited = unsafe { WaitForSingleObject(event, INFINITE) };

                    if waited != WAIT_OBJECT_0 {
                        return;
                    }

                    if let Ok(mut guard) = SINK.lock() {
                        if let Some(sink) = guard.as_mut() {
                            if sink.try_send(()).is_err() {
                                *guard = None;
                            }
                        }
                    }
                }
            });
        }

        std::future::pending::<()>().await;
    })
}
