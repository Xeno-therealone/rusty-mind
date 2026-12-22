//! System tray icon with a popup menu on click, on Windows.

use std::mem::size_of;
use std::sync::{mpsc as std_mpsc, Mutex, OnceLock};
use std::thread;

use iced::futures::{channel::mpsc, Stream, StreamExt};
use iced::{stream, Subscription};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE,
    NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
    DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, LoadIconW,
    PostQuitMessage, RegisterClassW, SetForegroundWindow, TrackPopupMenu,
    TranslateMessage, IDI_APPLICATION, MF_SEPARATOR, MF_STRING, MSG,
    TPM_RETURNCMD, WM_APP, WM_CLOSE, WM_CONTEXTMENU, WM_DESTROY, WM_LBUTTONUP,
    WM_RBUTTONUP, WNDCLASSW, WS_EX_TOOLWINDOW, WS_OVERLAPPED,
};

const TRAY_ICON_ID: u32 = 1;
const TRAY_CALLBACK: u32 = WM_APP + 1;

const MENU_OPEN: usize = 100;
const MENU_IDEAS: usize = 101;
const MENU_TRASH: usize = 102;
const MENU_SETTINGS: usize = 103;
const MENU_QUIT: usize = 104;

/// What the user picked in the tray.
#[derive(Debug, Clone, Copy)]
pub enum TrayAction {
    Open,
    ShowIdeas,
    ShowTrash,
    Settings,
    Quit,
}

static ACTION_SENDER: OnceLock<Mutex<Option<mpsc::Sender<TrayAction>>>> =
    OnceLock::new();

/// Adds the tray icon and turns menu picks into messages.
pub fn listen() -> Subscription<TrayAction> {
    Subscription::run(listen_stream)
}

fn listen_stream() -> impl Stream<Item = TrayAction> {
    stream::channel(4, async move |mut sender| {
        let (actions, mut receiver) = mpsc::channel::<TrayAction>(4);

        let cell = ACTION_SENDER.get_or_init(|| Mutex::new(None));
        if let Ok(mut guard) = cell.lock() {
            *guard = Some(actions);
        }

        let (ready_tx, ready_rx) = std_mpsc::channel::<()>();
        thread::spawn(move || run_tray_thread(ready_tx));
        let _ = ready_rx.recv();

        while let Some(action) = receiver.next().await {
            if sender.try_send(action).is_err() {
                break;
            }
        }
    })
}

fn run_tray_thread(ready: std_mpsc::Sender<()>) {
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());

        let class_name: Vec<u16> = "RustyMindTray\0".encode_utf16().collect();
        let window_name: Vec<u16> = "RustyMind\0".encode_utf16().collect();
        let tooltip: Vec<u16> = "RustyMind\0"
            .encode_utf16()
            .collect();

        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: class_name.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&class);

        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class_name.as_ptr(),
            window_name.as_ptr(),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            instance,
            std::ptr::null(),
        );

        if hwnd.is_null() {
            let _ = ready.send(());
            return;
        }

        let mut icon: NOTIFYICONDATAW = std::mem::zeroed();
        icon.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        icon.hWnd = hwnd;
        icon.uID = TRAY_ICON_ID;
        icon.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
        icon.uCallbackMessage = TRAY_CALLBACK;
        icon.hIcon = crate::icon::hicon(32)
            .unwrap_or_else(|| LoadIconW(std::ptr::null_mut(), IDI_APPLICATION));
        let tip_len = tooltip.len().min(icon.szTip.len());
        icon.szTip[..tip_len].copy_from_slice(&tooltip[..tip_len]);

        Shell_NotifyIconW(NIM_ADD, &icon);
        let _ = ready.send(());

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        Shell_NotifyIconW(NIM_DELETE, &icon);
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == TRAY_CALLBACK {
        match lparam as u32 {
            WM_LBUTTONUP | WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(hwnd),
            _ => {}
        }
        return 0;
    }

    if msg == WM_CLOSE {
        DestroyWindow(hwnd);
        return 0;
    }

    if msg == WM_DESTROY {
        PostQuitMessage(0);
        return 0;
    }

    DefWindowProcW(hwnd, msg, wparam, lparam)
}

unsafe fn show_menu(hwnd: HWND) {
    let menu = CreatePopupMenu();

    let open: Vec<u16> = "Open RustyMind\0".encode_utf16().collect();
    let ideas: Vec<u16> = "Ideas\0".encode_utf16().collect();
    let trash: Vec<u16> = "Trash\0".encode_utf16().collect();
    let settings: Vec<u16> = "Settings\0".encode_utf16().collect();
    let quit: Vec<u16> = "Quit\0".encode_utf16().collect();

    AppendMenuW(menu, MF_STRING, MENU_OPEN, open.as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    AppendMenuW(menu, MF_STRING, MENU_IDEAS, ideas.as_ptr());
    AppendMenuW(menu, MF_STRING, MENU_TRASH, trash.as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    AppendMenuW(menu, MF_STRING, MENU_SETTINGS, settings.as_ptr());
    AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
    AppendMenuW(menu, MF_STRING, MENU_QUIT, quit.as_ptr());

    let mut point: POINT = std::mem::zeroed();
    GetCursorPos(&mut point);

    // Needed so the menu closes when the user clicks elsewhere.
    SetForegroundWindow(hwnd);

    let command = TrackPopupMenu(
        menu,
        TPM_RETURNCMD,
        point.x,
        point.y,
        0,
        hwnd,
        std::ptr::null(),
    );

    DestroyMenu(menu);

    let action = match command as usize {
        MENU_OPEN => Some(TrayAction::Open),
        MENU_IDEAS => Some(TrayAction::ShowIdeas),
        MENU_TRASH => Some(TrayAction::ShowTrash),
        MENU_SETTINGS => Some(TrayAction::Settings),
        MENU_QUIT => Some(TrayAction::Quit),
        _ => None,
    };

    if let Some(action) = action {
        if let Ok(mut guard) = ACTION_SENDER
            .get_or_init(|| Mutex::new(None))
            .lock()
        {
            if let Some(sender) = guard.as_mut() {
                let _ = sender.try_send(action);
            }
        }
    }
}
