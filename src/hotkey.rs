//! Global hotkeys (Ctrl+T to capture an idea, Ctrl+Y to open the list)
//! on Windows, through the Win32 API.

use std::thread;

use iced::futures::{channel::mpsc, Stream, StreamExt};
use iced::{stream, Subscription};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, VK_T, VK_Y,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, MSG, WM_HOTKEY,
};

pub const CAPTURE_ID: i32 = 1;
pub const LIST_ID: i32 = 2;
pub const QUICK_ID: i32 = 3;

#[derive(Debug, Clone, Copy)]
pub enum Hotkey {
    Capture,
    List,
    Quick,
}

/// Registers Ctrl+T, Ctrl+Y and Shift+Ctrl+T and turns them into messages.
pub fn listen() -> Subscription<Hotkey> {
    Subscription::run(listen_stream)
}

fn listen_stream() -> impl Stream<Item = Hotkey> {
    stream::channel(4, async move |mut sender| {
        let (events, mut receiver) = mpsc::channel::<Hotkey>(4);
        let (ready_tx, ready_rx) = std::sync::mpsc::channel::<Result<(), String>>();

        thread::spawn(move || run_hotkey_thread(events, ready_tx));

        if let Ok(Err(reason)) = ready_rx.recv() {
            eprintln!("Global hotkeys unavailable: {reason}");
        }

        while let Some(hotkey) = receiver.next().await {
            if sender.try_send(hotkey).is_err() {
                break;
            }
        }
    })
}

fn run_hotkey_thread(
    mut events: mpsc::Sender<Hotkey>,
    ready: std::sync::mpsc::Sender<Result<(), String>>,
) {
    unsafe {
        let registered_t = RegisterHotKey(
            std::ptr::null_mut(),
            CAPTURE_ID,
            MOD_CONTROL | MOD_NOREPEAT,
            VK_T as u32,
        );
        let registered_y = RegisterHotKey(
            std::ptr::null_mut(),
            LIST_ID,
            MOD_CONTROL | MOD_NOREPEAT,
            VK_Y as u32,
        );
        let registered_quick = RegisterHotKey(
            std::ptr::null_mut(),
            QUICK_ID,
            MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT,
            VK_T as u32,
        );

        let result = match (registered_t, registered_y) {
            (0, _) => Err("Ctrl+T is already taken by another application".to_string()),
            (_, 0) => Err("Ctrl+Y is already taken by another application".to_string()),
            _ => Ok(()),
        };
        let _ = ready.send(result);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            if msg.message == WM_HOTKEY {
                let hotkey = match msg.wParam as i32 {
                    CAPTURE_ID => Hotkey::Capture,
                    LIST_ID => Hotkey::List,
                    QUICK_ID => Hotkey::Quick,
                    _ => continue,
                };

                if events.try_send(hotkey).is_err() {
                    break;
                }
            }

            DispatchMessageW(&msg);
        }

        if registered_t != 0 {
            UnregisterHotKey(std::ptr::null_mut(), CAPTURE_ID);
        }
        if registered_y != 0 {
            UnregisterHotKey(std::ptr::null_mut(), LIST_ID);
        }
        if registered_quick != 0 {
            UnregisterHotKey(std::ptr::null_mut(), QUICK_ID);
        }
    }
}
