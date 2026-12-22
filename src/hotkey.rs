//! Global hotkeys, registered through the Win32 API and rebindable at runtime.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use iced::futures::channel::mpsc;
use iced::{stream, Subscription};
use serde::{Deserialize, Serialize};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    PeekMessageW, MSG, PM_REMOVE, WM_HOTKEY, WM_QUIT,
};

pub const LIST_ID: i32 = 2;
pub const QUICK_ID: i32 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hotkey {
    List,
    Quick,
}

impl Hotkey {
    pub const ALL: [Hotkey; 2] = [Hotkey::List, Hotkey::Quick];

    pub fn id(self) -> i32 {
        match self {
            Hotkey::List => LIST_ID,
            Hotkey::Quick => QUICK_ID,
        }
    }

    pub fn from_id(id: i32) -> Option<Hotkey> {
        Hotkey::ALL.into_iter().find(|hotkey| hotkey.id() == id)
    }

    pub fn label(self) -> &'static str {
        match self {
            Hotkey::List => "Open list",
            Hotkey::Quick => "Quick capture",
        }
    }
}

/// A key combination the user can change, stored without Win32 values.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct KeyBind {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// A single character, or a name such as "F5" or "Space".
    pub key: String,
}

impl KeyBind {
    pub fn new(ctrl: bool, alt: bool, shift: bool, win: bool, key: &str) -> Self {
        Self {
            ctrl,
            alt,
            shift,
            win,
            key: key.to_string(),
        }
    }

    /// A key code the registration accepts, e.g. `T` or `F5`.
    pub fn virtual_key(&self) -> Option<u32> {
        const NAMED: &[(&str, u32)] = &[
            ("Space", 0x20),
            ("Enter", 0x0D),
            ("Tab", 0x09),
            ("Backspace", 0x08),
            ("Delete", 0x2E),
            ("Insert", 0x2D),
            ("Home", 0x24),
            ("End", 0x23),
            ("PageUp", 0x21),
            ("PageDown", 0x22),
            ("ArrowUp", 0x26),
            ("ArrowDown", 0x28),
            ("ArrowLeft", 0x25),
            ("ArrowRight", 0x27),
            ("Pause", 0x13),
            ("PrintScreen", 0x2C),
        ];

        if let Some((_, code)) = NAMED.iter().find(|(name, _)| *name == self.key) {
            return Some(*code);
        }

        if let Some(rest) = self.key.strip_prefix('F') {
            if let Ok(n) = rest.parse::<u32>() {
                if (1..=24).contains(&n) {
                    return Some(0x70 + n - 1);
                }
            }
        }

        let mut chars = self.key.chars();
        match (chars.next(), chars.next()) {
            (Some(c), None) if c.is_ascii_alphanumeric() => Some(c.to_ascii_uppercase() as u32),
            _ => None,
        }
    }

    /// A global hotkey needs a modifier, otherwise it swallows ordinary typing.
    pub fn is_registerable(&self) -> bool {
        (self.ctrl || self.alt || self.shift || self.win) && self.virtual_key().is_some()
    }

    fn modifiers(&self) -> u32 {
        let mut flags = MOD_NOREPEAT;

        if self.ctrl {
            flags |= MOD_CONTROL;
        }
        if self.alt {
            flags |= MOD_ALT;
        }
        if self.shift {
            flags |= MOD_SHIFT;
        }
        if self.win {
            flags |= MOD_WIN;
        }

        flags
    }
}

impl std::fmt::Display for KeyBind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut parts = Vec::new();

        if self.ctrl {
            parts.push("Ctrl");
        }
        if self.alt {
            parts.push("Alt");
        }
        if self.shift {
            parts.push("Shift");
        }
        if self.win {
            parts.push("Win");
        }
        parts.push(&self.key);

        write!(f, "{}", parts.join("+"))
    }
}

/// The global keybinds, in `Hotkey::ALL` order.
pub type Bindings = [KeyBind; 2];

/// Ctrl+Y, Ctrl+Shift+T.
pub fn defaults() -> Bindings {
    [
        KeyBind::new(true, false, false, false, "Y"),
        KeyBind::new(true, false, true, false, "T"),
    ]
}

/// Keybinds the hotkey thread should switch to.
static PENDING: Mutex<Option<Bindings>> = Mutex::new(None);
static STARTED: AtomicBool = AtomicBool::new(false);
static SINK: Mutex<Option<mpsc::Sender<Hotkey>>> = Mutex::new(None);
/// Ids of the binds the last registration pass could not claim.
static REFUSED: Mutex<Vec<i32>> = Mutex::new(Vec::new());

/// The binds Windows refused last time, e.g. because another app owns them.
pub fn refused() -> Vec<i32> {
    REFUSED.lock().map(|r| r.clone()).unwrap_or_default()
}

/// Applies these keybinds to the running hotkey thread.
pub fn rebind(bindings: Bindings) {
    if let Ok(mut pending) = PENDING.lock() {
        *pending = Some(bindings);
    }
}

/// Turns the global hotkeys into messages. The thread outlives the stream, so
/// a rebind only has to update `PENDING`.
pub fn listen(initial: Bindings) -> Subscription<Hotkey> {
    if let Ok(mut pending) = PENDING.lock() {
        if pending.is_none() {
            *pending = Some(initial);
        }
    }

    Subscription::run_with(0u8, watch)
}

fn watch(_: &u8) -> impl iced::futures::Stream<Item = Hotkey> {
    stream::channel(8, async move |sender| {
        if let Ok(mut sink) = SINK.lock() {
            *sink = Some(sender);
        }

        start_thread();
        std::future::pending::<()>().await;
    })
}

fn start_thread() {
    if STARTED.swap(true, Ordering::SeqCst) {
        return;
    }

    thread::spawn(run_hotkey_thread);
}

fn run_hotkey_thread() {
    let mut current: Option<Bindings> = None;

    loop {
        // Drain whatever Windows posted for this thread's queue.
        loop {
            let mut message: MSG = unsafe { std::mem::zeroed() };
            let got = unsafe { PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) };

            if got == 0 {
                break;
            }

            if message.message == WM_QUIT {
                return;
            }

            if message.message == WM_HOTKEY {
                if let Some(hotkey) = Hotkey::from_id(message.wParam as i32) {
                    if let Ok(mut sink) = SINK.lock() {
                        if let Some(sender) = sink.as_mut() {
                            if sender.try_send(hotkey).is_err() {
                                *sink = None;
                            }
                        }
                    }
                }
            }
        }

        let pending = PENDING.lock().ok().and_then(|mut pending| pending.take());

        if let Some(bindings) = pending {
            if current.as_ref() != Some(&bindings) {
                unsafe {
                    for hotkey in Hotkey::ALL {
                        UnregisterHotKey(std::ptr::null_mut(), hotkey.id());
                    }

                    let mut refused = Vec::new();

                    for (hotkey, bind) in Hotkey::ALL.iter().zip(bindings.iter()) {
                        if bind.is_registerable() {
                            let registered = RegisterHotKey(
                                std::ptr::null_mut(),
                                hotkey.id(),
                                bind.modifiers(),
                                bind.virtual_key().unwrap_or_default(),
                            );

                            if registered == 0 {
                                refused.push(hotkey.id());
                            }
                        }
                    }

                    if let Ok(mut slot) = REFUSED.lock() {
                        *slot = refused;
                    }
                }

                current = Some(bindings);
            }
        }

        thread::sleep(Duration::from_millis(15));
    }
}
