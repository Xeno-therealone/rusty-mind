// Hide the console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use iced::widget::{
    button, center, center_x, column, container, mouse_area, opaque, operation,
    row, scrollable, stack, text, text_input, Space, TextInput,
};
use iced::window;
use iced::{
    animation, keyboard, window::Position, Alignment, Background,
    Border, Color, Element, Font, Length, Padding, Size, Subscription, Task,
    Theme,
};
use serde::{Deserialize, Serialize};

mod hotkey;
mod tray;
mod icon;
mod updater;
#[cfg(windows)]
mod single;

const INPUT_ID: &str = "idea-input";
const FULL_SIZE: Size = Size::new(720.0, 640.0);
const MIN_SIZE: Size = Size::new(420.0, 320.0);
const COMPACT_SIZE: Size = Size::new(560.0, 150.0);

/// How long the "Copied" hint and the new-idea highlight linger.
const FEEDBACK_TIME: std::time::Duration = std::time::Duration::from_millis(1200);

/// Gap between the 1px nudge and the real resize, long enough for the OS to
/// process the nudge as its own size change (about three frames).
const SETTLE_DELAY: std::time::Duration = std::time::Duration::from_millis(50);

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Idea {
    id: String,
    #[serde(default)]
    created: Option<String>,
    text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Ideas,
    Trash,
}

struct AppState {
    ideas: Vec<Idea>,
    trash: Vec<Idea>,
    new_idea: String,
    search: String,
    tab: Tab,
    next_id: usize,
    save_failed: bool,
    copied: Option<String>,
    copied_at: Option<iced::time::Instant>,
    /// Only the idea box is shown, with no list around it (Shift+Ctrl+T).
    compact: bool,
    /// Drives the fade-in of the window contents.
    revealed: animation::Animation<bool>,
    /// The idea added last, shown with a fading highlight.
    last_added: Option<(String, iced::time::Instant)>,
    /// Window size to return to when leaving compact mode.
    full_size: Size,
    /// Card index -> time it was first drawn, so cards slide in one by one.
    card_seen: std::collections::HashMap<String, iced::time::Instant>,
    hovered: Option<String>,
    now: iced::time::Instant,
    /// Application settings for changeable preferences.
    settings: SettingsState,
    /// What the window's decorations are currently set to (iced can only toggle).
    decorations_actual: bool,
    /// A resize waiting to land after its initial nudge: (due time, id, size).
    pending_resize: Option<(iced::time::Instant, window::Id, Size)>,
    /// The list window, once this program has opened one.
    list_window: Option<window::Id>,
    /// The capture box, when the separate-windows setting is on.
    capture_window: Option<window::Id>,
    /// What the capture window's decorations are currently set to.
    capture_decorations: bool,
    /// The view that will show itself next, so windows opened afterwards
    /// can agree with the state.
    visible_view: View,
}

/// The two windows the app can show.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum View {
    #[default]
    List,
    Capture,
}

#[derive(Serialize, Deserialize)]
struct StoredData {
    ideas: Vec<Idea>,
    #[serde(default)]
    trash: Vec<Idea>,
    #[serde(default)]
    settings: Settings,
}

/// Settings that persist between launches.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Settings {
    decorations: bool,
    compact_on_launch: bool,
    /// Shows the capture box as its own window instead of resizing the list
    /// window into it. Off keeps the original single-window behaviour.
    split_windows: bool,
    /// Global hotkeys, in `hotkey::Hotkey::ALL` order.
    hotkeys: hotkey::Bindings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            decorations: false,
            compact_on_launch: false,
            split_windows: true,
            hotkeys: hotkey::defaults(),
        }
    }
}

#[derive(Debug, Clone)]
enum Message {
    AddIdea,
    RemoveIdea(String),
    RestoreIdea(String),
    DeletePermanently(String),
    EmptyTrash,
    IdeaInput(String),
    SearchInput(String),
    TabSelected(Tab),
    CopyIdea(String),
    KeyPressed(keyboard::Event),
    Hotkey(hotkey::Hotkey),
    TrayAction(tray::TrayAction),
    CloseRequested(window::Id),
    /// A rendered frame; carries the current time for animations.
    Tick(iced::time::Instant),
    /// Opens the compact capture box alone.
    QuickCapture,
    /// Leaves compact mode and shows the whole list.
    GoFull,
    /// Shows or hides the settings panel.
    ToggleSettings,
    /// Turns window decorations on or off.
    SetDecorations(bool),
    /// Starts in compact mode or not on next launch.
    SetCompactOnLaunch(bool),
    /// Lands the real resize once the 1px nudge has been processed.
    Settle(window::Id, Size),
    /// The pointer entered or left an idea card.
    CardHovered(String),
    CardUnhovered,
    /// Asks GitHub for the latest release.
    CheckUpdates,
    /// The update check finished.
    UpdatesChecked(updater::UpdateStatus),
    /// Opens the release page in the browser.
    OpenRelease(String),
    /// Downloads the release's installer and runs it.
    InstallUpdate(updater::Download),
    /// The installer was downloaded, or the download failed.
    UpdatePrepared(Result<std::path::PathBuf, String>),
    /// Starts listening for the next chord, to bind it to this hotkey.
    BeginRebind(hotkey::Hotkey),
    /// Abandons a capture and keeps the old chord.
    CancelRebind,
    /// Puts every global hotkey back to its default chord.
    ResetHotkeys,
    /// Another copy of the app was launched and wants this window.
    #[cfg(windows)]
    Activated,
    /// A window finished opening.
    WindowOpened(window::Id, View),
    /// Separates the views into their own windows, or merges them back.
    SetSplitWindows(bool),
    /// The in-window close button: hides to the tray, like the title bar would.
    HideWindow,
}

/// Settings state: the persisted values plus whether the panel is open.
#[derive(Debug, Clone)]
struct SettingsState {
    show_settings: bool,
    values: Settings,
    update: updater::UpdateStatus,
    /// The hotkey waiting for its new chord, while the panel says "Press keys…".
    capturing: Option<hotkey::Hotkey>,
    /// Why the last rebind was rejected, shown under the hotkey rows.
    warning: Option<String>,
    /// A chord just handed to Windows, to be confirmed once it registers:
    /// (hotkey, previous chord, attempted chord, when to check).
    rebind_check: Option<(hotkey::Hotkey, hotkey::KeyBind, hotkey::KeyBind, iced::time::Instant)>,
}

impl AppState {
    fn load() -> Self {
        let data = load_data();

        let next_id = data
            .ideas
            .iter()
            .chain(data.trash.iter())
            .filter_map(|idea| idea.id.strip_prefix("idea-"))
            .filter_map(|n| n.parse::<usize>().ok())
            .max()
            .map_or(1, |n| n + 1);

        Self {
            ideas: data.ideas,
            trash: data.trash,
            new_idea: String::new(),
            search: String::new(),
            tab: Tab::Ideas,
            next_id,
            save_failed: false,
            copied: None,
            copied_at: None,
            compact: data.settings.compact_on_launch,
            revealed: animation::Animation::new(false)
                .quick()
                .easing(animation::Easing::EaseOutCubic)
                .go(true, iced::time::Instant::now()),
            last_added: None,
            full_size: FULL_SIZE,
            card_seen: std::collections::HashMap::new(),
            hovered: None,
            now: iced::time::Instant::now(),
            settings: SettingsState {
                show_settings: false,
                values: data.settings.clone(),
                update: updater::UpdateStatus::Idle,
                capturing: None,
                warning: None,
                rebind_check: None,
            },
            decorations_actual: true,
            pending_resize: None,
            list_window: None,
            capture_window: None,
            capture_decorations: true,
            visible_view: if data.settings.compact_on_launch {
                View::Capture
            } else {
                View::List
            },
        }
    }

    fn save(&mut self) {
        let data = StoredData {
            ideas: self.ideas.clone(),
            trash: self.trash.clone(),
            settings: self.settings.values.clone(),
        };

        self.save_failed = save_data(&data).is_err();
    }

    /// Remembers the window-border choice.
    fn set_decorations(&mut self, on: bool) {
        self.settings.values.decorations = on;
        self.save();
    }

    /// Index of a hotkey in `hotkey::Hotkey::ALL` order.
    fn hotkey_index(hotkey: hotkey::Hotkey) -> Option<usize> {
        hotkey::Hotkey::ALL.iter().position(|entry| *entry == hotkey)
    }

    /// Applies a new chord, unless another hotkey already owns it.
    fn apply_bind(&mut self, hotkey: hotkey::Hotkey, bind: hotkey::KeyBind) {
        let Some(index) = Self::hotkey_index(hotkey) else {
            return;
        };

        if !bind.is_registerable() {
            self.settings.warning =
                Some("Use at least one modifier (Ctrl, Alt, Shift or Win).".into());
            return;
        }

        let taken = hotkey::Hotkey::ALL
            .iter()
            .filter(|other| **other != hotkey)
            .any(|other| self.settings.values.hotkeys[Self::hotkey_index(*other).unwrap_or(0)] == bind);

        if taken {
            self.settings.warning =
                Some(format!("{bind} is already used by another shortcut."));
            return;
        }

        let previous = self.settings.values.hotkeys[index].clone();
        self.settings.warning = None;
        self.settings.capturing = None;
        self.settings.values.hotkeys[index] = bind.clone();
        self.settings.rebind_check = Some((
            hotkey,
            previous,
            bind,
            self.now + std::time::Duration::from_millis(150),
        ));
        self.save();
        hotkey::rebind(self.settings.values.hotkeys.clone());
    }

    /// After a rebind, Windows may still refuse a chord another app owns.
    /// In that case the old chord comes back and the panel explains why.
    fn settle_rebind(&mut self, now: iced::time::Instant) {
        let Some((hotkey, previous, attempted, due)) = self.settings.rebind_check.clone() else {
            return;
        };

        if now < due {
            return;
        }

        self.settings.rebind_check = None;

        if !hotkey::refused().contains(&hotkey.id()) {
            return;
        }

        if let Some(index) = Self::hotkey_index(hotkey) {
            self.settings.values.hotkeys[index] = previous.clone();
            self.settings.warning = Some(format!(
                "Windows would not hand out {attempted}; kept {previous}."
            ));
            self.save();
            hotkey::rebind(self.settings.values.hotkeys.clone());
        }
    }

    /// Puts every global hotkey back to its default chord.
    fn reset_hotkeys(&mut self) {
        self.settings.warning = None;
        self.settings.capturing = None;
        self.settings.rebind_check = None;
        self.settings.values.hotkeys = hotkey::defaults();
        self.save();
        hotkey::rebind(self.settings.values.hotkeys.clone());
    }

    /// The window should be borderless when the capture box is open
    /// or when the user has turned decorations off.
    fn wants_borderless(&self) -> bool {
        self.compact || !self.settings.values.decorations
    }

    /// Records the borderless state and reports whether the window must be
    /// toggled to reach it. iced can only toggle decorations, so we remember
    /// what we last applied and toggle only on a mismatch.
    /// The separate-windows mode is on, with a second window actually open.
    fn split(&self) -> bool {
        self.settings.values.split_windows && self.capture_window.is_some()
    }

    fn sync_decorations(&mut self) -> bool {
        let borderless = self.wants_borderless();
        let toggle = borderless == self.decorations_actual;

        if toggle {
            self.decorations_actual = !borderless;
        }

        toggle
    }

    fn add_idea(&mut self) {
        let text = self.new_idea.trim().to_string();
        if text.is_empty() {
            return;
        }

        self.ideas.push(Idea {
            id: format!("idea-{}", self.next_id),
            created: Some(timestamp()),
            text: text.clone(),
        });
        self.next_id += 1;
        self.new_idea.clear();
        self.last_added = Some((text, self.now));
        self.save();
    }

    /// Restarts the fade-in of the window contents from the beginning.
    fn play_reveal(&mut self) {
        let now = iced::time::Instant::now();
        self.now = now;
        self.revealed = animation::Animation::new(false)
            .quick()
            .easing(animation::Easing::EaseOutCubic)
            .go(true, now);
        // Restart the staggered card entrance each time the window pops up.
        for at in self.card_seen.values_mut() {
            *at = now;
        }
    }

    /// Progress of a card's slide-in: 0.0 right when it appears, 1.0 a
    /// moment later. Cards are registered by `track_cards` on each tick.
    fn card_progress(&self, key: &str, now: iced::time::Instant) -> f32 {
        let Some(seen) = self.card_seen.get(key) else {
            return 1.0;
        };
        let elapsed = now.saturating_duration_since(*seen).as_secs_f32();

        (elapsed / 0.3).min(1.0)
    }

    /// Registers newly visible ideas so they animate in, and forgets
    /// ideas that are gone.
    fn track_cards(&mut self, now: iced::time::Instant) {
        let ids: Vec<String> = self
            .ideas
            .iter()
            .chain(self.trash.iter())
            .map(|idea| idea.id.clone())
            .collect();

        for id in &ids {
            self.card_seen.entry(id.clone()).or_insert(now);
        }

        self.card_seen.retain(|id, _| ids.contains(id));
    }

    fn remove_idea(&mut self, id: &str) {
        if let Some(pos) = self.ideas.iter().position(|idea| idea.id == id) {
            let idea = self.ideas.remove(pos);
            self.trash.push(idea);
            self.save();
        }
    }

    fn restore_idea(&mut self, id: &str) {
        if let Some(pos) = self.trash.iter().position(|idea| idea.id == id) {
            let idea = self.trash.remove(pos);
            self.ideas.push(idea);
            self.save();
        }
    }

    fn delete_permanently(&mut self, id: &str) {
        self.trash.retain(|idea| idea.id != id);
        self.save();
    }

    fn empty_trash(&mut self) {
        self.trash.clear();
        self.save();
    }

    fn visible_ideas(&self) -> Vec<&Idea> {
        let query = self.search.trim().to_lowercase();

        self.ideas
            .iter()
            .filter(|idea| query.is_empty() || idea.text.to_lowercase().contains(&query))
            .collect()
    }

    fn visible_trash(&self) -> Vec<&Idea> {
        let query = self.search.trim().to_lowercase();

        self.trash
            .iter()
            .filter(|idea| query.is_empty() || idea.text.to_lowercase().contains(&query))
            .collect()
    }

    fn handle_key(&mut self, event: keyboard::Event) -> Task<Message> {
        let keyboard::Event::KeyPressed {
            key,
            modifiers,
            repeat: false,
            ..
        } = event
        else {
            return Task::none();
        };

        // While a hotkey is being rebound, the very next chord is the answer.
        if let Some(hotkey) = self.settings.capturing {
            if key.as_ref() == keyboard::Key::Named(keyboard::key::Named::Escape) {
                self.settings.capturing = None;
                self.settings.warning = None;
                return Task::none();
            }

            // Bare modifier presses only mean the chord is still being pressed.
            if let Some(name) = key_name(key.as_ref()) {
                let bind = hotkey::KeyBind::new(
                    modifiers.control(),
                    modifiers.alt(),
                    modifiers.shift(),
                    modifiers.logo(),
                    &name,
                );
                self.apply_bind(hotkey, bind);
            }

            return Task::none();
        }

        match key.as_ref() {
            keyboard::Key::Named(keyboard::key::Named::Escape) => {
                if self.compact {
                    self.new_idea.clear();
                    hide_active(self)
                } else if !self.search.is_empty() {
                    self.search.clear();
                    Task::none()
                } else if !self.new_idea.is_empty() {
                    self.new_idea.clear();
                    Task::none()
                } else {
                    hide_active(self)
                }
            }
            keyboard::Key::Named(keyboard::key::Named::Tab) => {
                self.tab = match self.tab {
                    Tab::Ideas => Tab::Trash,
                    Tab::Trash => Tab::Ideas,
                };
                Task::none()
            }
            _ => Task::none(),
        }
    }
}

/// The name `hotkey::KeyBind` stores for a pressed key, or `None` when the
/// press is a bare modifier that cannot end a chord.
fn key_name(key: keyboard::Key<&str>) -> Option<String> {
    use keyboard::key::Named;

    match key {
        keyboard::Key::Character(text) => {
            let mut chars = text.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => Some(c.to_ascii_uppercase().to_string()),
                _ => None,
            }
        }
        keyboard::Key::Named(named) => {
            let name = match named {
                Named::Space => "Space",
                Named::Enter => "Enter",
                Named::Tab => "Tab",
                Named::Backspace => "Backspace",
                Named::Delete => "Delete",
                Named::Insert => "Insert",
                Named::Home => "Home",
                Named::End => "End",
                Named::PageUp => "PageUp",
                Named::PageDown => "PageDown",
                Named::ArrowUp => "ArrowUp",
                Named::ArrowDown => "ArrowDown",
                Named::ArrowLeft => "ArrowLeft",
                Named::ArrowRight => "ArrowRight",
                Named::Pause => "Pause",
                Named::PrintScreen => "PrintScreen",
                Named::F1 => "F1",
                Named::F2 => "F2",
                Named::F3 => "F3",
                Named::F4 => "F4",
                Named::F5 => "F5",
                Named::F6 => "F6",
                Named::F7 => "F7",
                Named::F8 => "F8",
                Named::F9 => "F9",
                Named::F10 => "F10",
                Named::F11 => "F11",
                Named::F12 => "F12",
                Named::F13 => "F13",
                Named::F14 => "F14",
                Named::F15 => "F15",
                Named::F16 => "F16",
                Named::F17 => "F17",
                Named::F18 => "F18",
                Named::F19 => "F19",
                Named::F20 => "F20",
                Named::F21 => "F21",
                Named::F22 => "F22",
                Named::F23 => "F23",
                Named::F24 => "F24",
                _ => return None,
            };

            Some(name.to_string())
        }
        _ => None,
    }
}

/// Hides the window completely, leaving only the tray icon.
fn hide_window(id: window::Id) -> Task<Message> {
    window::set_mode(id, window::Mode::Hidden)
}

/// Brings the window back from the tray, in front of other windows.
fn show_window(id: window::Id) -> Task<Message> {
    Task::batch([
        window::set_mode(id, window::Mode::Windowed),
        window::gain_focus(id),
    ])
}

/// Resizes the window, shows it in front, and applies the borderless
/// state that matches the current mode and settings.
fn present(state: &mut AppState, compact: bool, focus_input: bool) -> Task<Message> {
    if state.split() {
        return present_split(state, compact, focus_input);
    }

    let full_size = state.full_size;
    let toggle_decorations = state.sync_decorations();

    window::latest().and_then(move |id| {
        Task::batch([
            set_compact(id, compact, full_size),
            if toggle_decorations {
                window::toggle_decorations(id)
            } else {
                Task::none()
            },
            show_window(id),
            if focus_input {
                operation::focus(INPUT_ID)
            } else {
                Task::none()
            },
        ])
    })
}

/// Shows whichever of the two windows belongs to the requested view and hides
/// the other. Neither window is ever resized, so the list keeps the size the
/// user gave it.
fn present_split(state: &mut AppState, compact: bool, focus_input: bool) -> Task<Message> {
    let Some(list) = state.list_window else {
        return Task::none();
    };
    let Some(capture) = state.capture_window else {
        return Task::none();
    };

    let input = if focus_input {
        operation::focus(INPUT_ID)
    } else {
        Task::none()
    };

    if compact {
        state.visible_view = View::Capture;

        Task::batch([
            hide_window(list),
            show_window(capture),
            input,
        ])
    } else {
        state.visible_view = View::List;

        let toggle = state.sync_decorations();

        Task::batch([
            hide_window(capture),
            show_window(list),
            if toggle {
                window::toggle_decorations(list)
            } else {
                Task::none()
            },
            input,
        ])
    }
}

/// Hides whatever is on screen, leaving only the tray icon.
fn hide_active(state: &AppState) -> Task<Message> {
    if state.split() {
        let mut work = Vec::new();

        if let Some(id) = state.list_window {
            work.push(hide_window(id));
        }

        if let Some(id) = state.capture_window {
            work.push(hide_window(id));
        }

        Task::batch(work)
    } else {
        window::latest().and_then(|id| hide_window(id))
    }
}

/// Switches the window between compact (capture box only) and full size.
///
/// The edge is stepped instead of jumped: a programmatic resize straight to
/// the new size leaves the drawing surface laid out for the old window, while
/// dragging the edge relayouts it correctly. A 1px nudge first, then the real
/// size on the next frame, walks the same path a drag does.
fn set_compact(id: window::Id, compact: bool, full_size: Size) -> Task<Message> {
    let size = if compact { COMPACT_SIZE } else { full_size };
    let nudged = Size::new(size.width + 1.0, size.height + 1.0);

    Task::batch([
        window::set_min_size(id, if compact { None } else { Some(MIN_SIZE) }),
        window::set_resizable(id, !compact),
        window::resize(id, nudged),
        Task::done(Message::Settle(id, size)),
    ])
}

fn timestamp() -> String {
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    seconds.to_string()
}

fn format_age(created: &Option<String>, now: u64) -> Option<String> {
    let created: u64 = created.as_ref()?.parse().ok()?;
    let age = now.saturating_sub(created);

    Some(match age {
        0..=59 => "just now".to_string(),
        60..=3599 => format!("{}m ago", age / 60),
        3600..=86399 => format!("{}h ago", age / 3600),
        _ => format!("{}d ago", age / 86400),
    })
}

fn now_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn data_path() -> Option<std::path::PathBuf> {
    dirs::data_local_dir().map(|base| {
        base.join("XenoWorx").join("RustyMind").join("ideas.json")
    })
}

/// The file earlier versions wrote to the user's home directory.
fn legacy_data_path() -> Option<std::path::PathBuf> {
    dirs::home_dir().map(|home| home.join(".rusty-mind-ideas.json"))
}

/// Moves a pre-installer data file into the new location once, so an upgrade
/// keeps the user's ideas and settings.
fn migrate_legacy_data(target: &std::path::Path) {
    if target.exists() {
        return;
    }

    let Some(legacy) = legacy_data_path() else {
        return;
    };

    let Some(parent) = target.parent() else {
        return;
    };

    if !legacy.exists() || std::fs::create_dir_all(parent).is_err() {
        return;
    }

    if std::fs::rename(&legacy, target).is_err() {
        // A cross-volume move cannot rename; copy instead and leave the
        // original in place rather than risk losing it.
        let _ = std::fs::copy(&legacy, target);
    }
}

fn load_data() -> StoredData {
    let empty = || StoredData {
        ideas: Vec::new(),
        trash: Vec::new(),
        settings: Settings::default(),
    };

    let Some(path) = data_path() else {
        return empty();
    };

    migrate_legacy_data(&path);

    let Ok(content) = std::fs::read_to_string(&path) else {
        return empty();
    };

    // Older versions stored a bare array of ideas.
    if let Ok(ideas) = serde_json::from_str::<Vec<Idea>>(&content) {
        return StoredData {
            ideas,
            trash: Vec::new(),
            settings: Settings::default(),
        };
    }

    serde_json::from_str(&content).unwrap_or_else(|_| empty())
}

fn save_data(data: &StoredData) -> std::io::Result<()> {
    let path = data_path()
        .ok_or_else(|| std::io::Error::other("no home directory"))?;
    let json = serde_json::to_string(data)
        .map_err(|e| std::io::Error::other(e.to_string()))?;

    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    std::fs::write(path, json)
}

fn update(state: &mut AppState, message: Message) -> Task<Message> {
    match message {
        Message::AddIdea => {
            let had_text = !state.new_idea.trim().is_empty();
            state.add_idea();

            // In the capture box, adding an idea finishes the job: hide again.
            if had_text && state.compact {
                hide_active(state)
            } else {
                Task::none()
            }
        }
        Message::RemoveIdea(id) => {
            state.remove_idea(&id);
            Task::none()
        }
        Message::RestoreIdea(id) => {
            state.restore_idea(&id);
            Task::none()
        }
        Message::DeletePermanently(id) => {
            state.delete_permanently(&id);
            Task::none()
        }
        Message::EmptyTrash => {
            state.empty_trash();
            Task::none()
        }
        Message::IdeaInput(text) => {
            state.new_idea = text;
            Task::none()
        }
        Message::SearchInput(text) => {
            state.search = text;
            Task::none()
        }
        Message::TabSelected(tab) => {
            state.tab = tab;
            Task::none()
        }
        Message::CopyIdea(id) => {
            let text = state
                .ideas
                .iter()
                .chain(state.trash.iter())
                .find(|idea| idea.id == id)
                .map(|idea| idea.text.clone());

            state.copied = text.clone();
            state.copied_at = Some(state.now);

            match text {
                Some(text) => iced::clipboard::write(text),
                None => Task::none(),
            }
        }
        Message::KeyPressed(event) => return state.handle_key(event),
        Message::Hotkey(hotkey::Hotkey::List) => {
            state.compact = false;
            state.play_reveal();
            present(state, false, false)
        }
        Message::Hotkey(hotkey::Hotkey::Quick) => {
            state.compact = true;
            state.play_reveal();
            present(state, true, true)
        }
        Message::BeginRebind(hotkey) => {
            state.settings.capturing = Some(hotkey);
            state.settings.warning = None;
            Task::none()
        }
        Message::CancelRebind => {
            state.settings.capturing = None;
            state.settings.warning = None;
            Task::none()
        }
        Message::ResetHotkeys => {
            state.reset_hotkeys();
            Task::none()
        }
        Message::QuickCapture => {
            state.compact = true;
            state.play_reveal();
            present(state, true, true)
        }
        Message::GoFull => {
            state.compact = false;
            state.play_reveal();
            present(state, false, false)
        }
        Message::Tick(now) => {
            state.now = now;
            state.track_cards(now);
            state.settle_rebind(now);

            if let Some(at) = state.copied_at {
                if now.saturating_duration_since(at) >= FEEDBACK_TIME {
                    state.copied = None;
                    state.copied_at = None;
                }
            }

            if let Some((_, at)) = &state.last_added {
                if now.saturating_duration_since(*at) >= FEEDBACK_TIME {
                    state.last_added = None;
                }
            }

            if let Some((due, id, size)) = state.pending_resize {
                if now >= due {
                    state.pending_resize = None;
                    return window::resize(id, size);
                }
            }

            Task::none()
        }
        Message::Settle(id, size) => {
            state.pending_resize =
                Some((state.now + SETTLE_DELAY, id, size));

            Task::none()
        }
        Message::TrayAction(action) => {
            state.compact = false;
            state.revealed.go_mut(true, state.now);

            match action {
                tray::TrayAction::Open => present(state, false, false),
                tray::TrayAction::ShowIdeas => {
                    state.tab = Tab::Ideas;
                    present(state, false, false)
                }
                tray::TrayAction::ShowTrash => {
                    state.tab = Tab::Trash;
                    present(state, false, false)
                }
                tray::TrayAction::Settings => {
                    state.settings.show_settings = true;
                    present(state, false, false)
                }
                tray::TrayAction::Quit => iced::exit(),
            }
        }
        // The window button only hides the app; quit from the tray menu.
        Message::CloseRequested(id) => {
            if state.split() && Some(id) == state.capture_window {
                state.new_idea.clear();
                return Task::batch([
                    hide_window(id),
                    state.list_window.map(hide_window).unwrap_or_else(Task::none),
                ]);
            }

            hide_active(state)
        }
        Message::ToggleSettings => {
            state.settings.show_settings = !state.settings.show_settings;
            Task::none()
        }
        Message::SetDecorations(on) => {
            state.set_decorations(on);

            if state.split() {
                state.capture_decorations = state.settings.values.decorations;

                let mut work = Vec::new();

                if let Some(id) = state.capture_window {
                    work.push(window::toggle_decorations(id));
                }

                if let Some(id) = state.list_window {
                    let toggle = state.sync_decorations();

                    if toggle {
                        work.push(window::toggle_decorations(id));
                    }
                }

                Task::batch(work)
            } else {
                let toggle = state.sync_decorations();

                if toggle {
                    window::latest().and_then(window::toggle_decorations)
                } else {
                    Task::none()
                }
            }
        }
        Message::SetCompactOnLaunch(on) => {
            state.settings.values.compact_on_launch = on;
            state.save();
            Task::none()
        }
        Message::HideWindow => hide_active(state),
        Message::SetSplitWindows(on) => {
            state.settings.values.split_windows = on;
            state.save();

            if !on {
                if let Some(id) = state.capture_window.take() {
                    state.visible_view = View::List;

                    let mut work = vec![window::close(id)];

                    if let Some(list) = state.list_window {
                        work.push(show_window(list));

                        if state.sync_decorations() {
                            work.push(window::toggle_decorations(list));
                        }
                    }

                    return Task::batch(work);
                }

                return Task::none();
            }

            let settings = window::Settings {
                size: COMPACT_SIZE,
                position: window::Position::Centered,
                resizable: false,
                decorations: state.settings.values.decorations,
                exit_on_close_request: false,
                icon: icon::window_icon(),
                visible: false,
                ..window::Settings::default()
            };

            let (id, open) = window::open(settings);

            state.capture_window = Some(id);
            state.capture_decorations = state.settings.values.decorations;

            let reveal = matches!(state.visible_view, View::Capture);

            open.discard().chain(Task::done(Message::WindowOpened(id, View::Capture)))
                .chain(if reveal {
                    present(state, true, true)
                } else {
                    Task::none()
                })
        }
        Message::WindowOpened(id, View::List) => {
            state.list_window = Some(id);

            let toggle = state.sync_decorations();

            let mut work = Vec::new();

            if state.split() && state.visible_view == View::Capture {
                work.push(hide_window(id));
            }

            if toggle {
                work.push(window::toggle_decorations(id));
            }

            Task::batch(work)
        }
        Message::WindowOpened(id, View::Capture) => {
            state.capture_window = Some(id);

            let mut work = Vec::new();

            if state.settings.values.compact_on_launch {
                if let Some(list) = state.list_window {
                    work.push(hide_window(list));
                }
            } else {
                work.push(hide_window(id));
            }

            Task::batch(work)
        }
        Message::CardHovered(id) => {
            state.hovered = Some(id);
            Task::none()
        }
        Message::CardUnhovered => {
            state.hovered = None;
            Task::none()
        }
        Message::CheckUpdates => {
            state.settings.update = updater::UpdateStatus::Checking;
            Task::perform(
                async { updater::check() },
                Message::UpdatesChecked,
            )
        }
        Message::UpdatesChecked(status) => {
            state.settings.update = status;
            Task::none()
        }
        Message::OpenRelease(url) => {
            if url.starts_with("https://github.com/") {
                updater::open_in_browser(&url);
            }
            Task::none()
        }
        Message::InstallUpdate(installer) => {
            state.settings.update = updater::UpdateStatus::Downloading {
                version: installer.version.clone(),
            };

            Task::perform(
                async move {
                    let dir = dirs::cache_dir()
                        .unwrap_or_else(std::env::temp_dir)
                        .join("RustyMind")
                        .join("updates");

                    updater::download(&installer, &dir)
                },
                |result| Message::UpdatePrepared(result.map_err(|err| err.to_string())),
            )
        }
        Message::UpdatePrepared(Ok(path)) => {
            if let Err(message) = updater::run_installer(&path) {
                state.settings.update = updater::UpdateStatus::Error(format!(
                    "{message} The installer is saved at {}.",
                    path.display()
                ));
                return Task::none();
            }

            iced::exit()
        }
        Message::UpdatePrepared(Err(message)) => {
            state.settings.update = updater::UpdateStatus::Error(message);
            Task::none()
        }
        // Another launch asked for the app: leave quick capture, show the
        // full list, and come to the front.
        #[cfg(windows)]
        Message::Activated => {
            state.settings.show_settings = false;
            state.compact = false;
            state.play_reveal();
            present(state, false, false)
        }
    }
}

/// Settings panel drawn as an overlay on top of the list.
fn settings_view(state: &AppState) -> Element<'_, Message> {
    let muted = Color::from_rgb(0.55, 0.56, 0.63);

    let toggle = |label: &'static str, on: bool, message: Message| {
        row![
            text(label).size(14),
            Space::new().width(Length::Fill),
            button(text(if on { "On" } else { "Off" }).size(12))
                .on_press(message)
                .padding(Padding::from([4, 12]))
                .style(move |theme, status| {
                    if on {
                        button::primary(theme, status)
                    } else {
                        button::secondary(theme, status)
                    }
                }),
        ]
        .spacing(8)
        .align_y(Alignment::Center)
    };

    let panel = container(
        column![
            row![
                text("Settings").size(18),
                Space::new().width(Length::Fill),
                icon_button("Close", Message::ToggleSettings),
            ]
            .align_y(Alignment::Center),
            toggle(
                "Window borders",
                state.settings.values.decorations,
                Message::SetDecorations(!state.settings.values.decorations),
            ),
            toggle(
                "Start minimized to tray",
                state.settings.values.compact_on_launch,
                Message::SetCompactOnLaunch(!state.settings.values.compact_on_launch),
            ),
            toggle(
                "Separate capture window",
                state.settings.values.split_windows,
                Message::SetSplitWindows(!state.settings.values.split_windows),
            ),
            text("Updates").size(12).color(muted),
            updates_section(state),
            text("Hotkeys").size(12).color(muted),
            hotkeys_section(state),
        ]
        .spacing(14)
        .padding(18),
    )
    .width(360)
    .style(|theme| {
        let palette = theme.extended_palette();
        container::Style {
            background: Some(Background::Color(palette.background.weak.color)),
            text_color: Some(palette.background.weak.text),
            border: Border {
                color: palette.background.strong.color,
                width: 1.0,
                radius: 12.0.into(),
            },
            ..container::Style::default()
        }
    });

    // A full-size dim layer catches clicks outside the panel and closes it.
    let scrim = mouse_area(
        container(Space::new().width(Length::Fill).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style {
                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.45))),
                ..container::Style::default()
            }),
    )
    .on_press(Message::ToggleSettings);

    stack([
        scrim.into(),
        opaque(center(panel).width(Length::Fill).height(Length::Fill)),
    ])
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// One row per global hotkey, each showing its chord and capturing a new one,
/// plus a reset button and any warning from the last rejected change.
fn hotkeys_section(state: &AppState) -> Element<'_, Message> {
    let muted = Color::from_rgb(0.55, 0.56, 0.63);
    let mut items = column![].spacing(6);

    for (index, hotkey) in hotkey::Hotkey::ALL.iter().enumerate() {
        let bind = &state.settings.values.hotkeys[index];
        let capturing = state.settings.capturing == Some(*hotkey);
        let shown = if capturing {
            "Press keys…".to_string()
        } else {
            bind.to_string()
        };

        items = items.push(
            row![
                text(hotkey.label()).size(13),
                Space::new().width(Length::Fill),
                button(text(shown).size(12))
                    .on_press(if capturing {
                        Message::CancelRebind
                    } else {
                        Message::BeginRebind(*hotkey)
                    })
                    .padding(Padding::from([4, 12]))
                    .style(move |theme, status| {
                        if capturing {
                            button::primary(theme, status)
                        } else {
                            button::secondary(theme, status)
                        }
                    }),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }

    items = items.push(
        row![
            text("Esc to cancel").size(11).color(muted),
            Space::new().width(Length::Fill),
            button(text("Reset to defaults").size(12))
                .on_press(Message::ResetHotkeys)
                .padding(Padding::from([4, 12])),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );

    if let Some(warning) = &state.settings.warning {
        items = items.push(
            text(warning.clone())
                .size(11)
                .color(Color::from_rgb(0.95, 0.55, 0.45)),
        );
    }

    items.into()
}

/// Version line, update button, and the result of the last check.
fn updates_section(state: &AppState) -> Element<'_, Message> {
    let muted = Color::from_rgb(0.55, 0.56, 0.63);
    let current = format!("RustyMind v{}", updater::CURRENT);

    let mut items = column![].spacing(6).push(
        row![
            text(current).size(12).color(muted),
            Space::new().width(Length::Fill),
            match state.settings.update {
                updater::UpdateStatus::Checking => button(text("Checking…").size(12)).padding(Padding::from([4, 12])),
                _ => button(text("Check for updates").size(12))
                    .on_press(Message::CheckUpdates)
                    .padding(Padding::from([4, 12])),
            },
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );

    match &state.settings.update {
        updater::UpdateStatus::Idle | updater::UpdateStatus::Checking => {}
        updater::UpdateStatus::UpToDate => items = items.push(
            text("You're running the latest version.").size(11).color(muted),
        ),
        updater::UpdateStatus::NoReleases => items = items.push(
            text("No releases published yet.").size(11).color(muted),
        ),
        updater::UpdateStatus::Available {
            version,
            page,
            download,
        } => {
            items = items.push(
                text(format!("Version {version} is available."))
                    .size(11)
                    .color(muted),
            );

            items = items.push(match download {
                Some(installer) => row![
                    button(text("Download and install").size(12))
                        .on_press(Message::InstallUpdate(installer.clone()))
                        .padding(Padding::from([4, 12])),
                    button(text("Release notes").size(12))
                        .on_press(Message::OpenRelease(page.clone()))
                        .padding(Padding::from([4, 12]))
                        .style(button::text),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                None => row![
                    text("This release has no installer attached.")
                        .size(11)
                        .color(muted),
                    button(text("Release page").size(12))
                        .on_press(Message::OpenRelease(page.clone()))
                        .padding(Padding::from([4, 12])),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            });
        }
        updater::UpdateStatus::Downloading { version } => {
            items = items.push(
                text(format!("Downloading version {version}…"))
                    .size(11)
                    .color(muted),
            );
        }
        updater::UpdateStatus::Error(message) => items = items.push(
            text(message.clone())
                .size(11)
                .color(Color::from_rgb(0.95, 0.45, 0.45)),
        ),
    }

    items.into()
}

fn view(state: &AppState, window: window::Id) -> Element<'_, Message> {
    let now = now_seconds();
    // Fades the contents in when the window pops up.
    let reveal = state
        .revealed
        .interpolate(0.0_f32, 1.0_f32, state.now);

    // The separate capture window only ever draws the capture box.
    if Some(window) == state.capture_window {
        return compact_view(state, reveal);
    }

    if state.compact {
        return compact_view(state, reveal);
    }

    let tabs = row![
        tab_button("Ideas", Tab::Ideas, state.tab, state.ideas.len()),
        tab_button("Trash", Tab::Trash, state.tab, state.trash.len()),
    ]
    .spacing(8);

    let search = text_input("Search ideas...", &state.search)
        .on_input(Message::SearchInput)
        .padding(10)
        .width(Length::Fill);

    let add_row = idea_input(state, 16);

    let list: Element<'_, Message> = match state.tab {
        Tab::Ideas => {
            let ideas = state.visible_ideas();

            if ideas.is_empty() {
                empty_hint(
                    if state.search.is_empty() {
                        "No ideas yet. Type one above and press Enter."
                    } else {
                        "No ideas match your search."
                    },
                )
            } else {
                let mut list = column![].spacing(8);

                for (index, idea) in ideas.iter().enumerate() {
                    let age = format_age(&idea.created, now);

                    // Newly added ideas glow briefly, fading out over time.
                    let highlight = state
                        .last_added
                        .as_ref()
                        .filter(|(added, _)| *added == idea.text)
                        .map_or(0.0, |(_, at)| {
                            let elapsed = state.now.saturating_duration_since(*at);
                            let span = FEEDBACK_TIME.as_secs_f32();
                            1.0 - (elapsed.as_secs_f32() / span).min(1.0)
                        });

                    // Cards slide in when they first show up.
                    let entrance = ease_out(state.card_progress(&idea.id, state.now));
                    let hovered = state.hovered.as_deref() == Some(idea.id.as_str());

                    let meta = row![
                        text(age.unwrap_or_default())
                            .size(12)
                            .color(Color::from_rgb(0.55, 0.56, 0.63)),
                        Space::new().width(Length::Fill),
                        icon_button("Copy", Message::CopyIdea(idea.id.clone())),
                        icon_button("Delete", Message::RemoveIdea(idea.id.clone())),
                    ]
                    .spacing(4)
                    .align_y(Alignment::Center);

                    let card = column![
                        text(&idea.text)
                            .width(Length::Fill)
                            .color(Color::from_rgb(0.83, 0.84, 0.9).scale_alpha(0.3 + 0.7 * entrance)),
                        meta,
                    ]
                    .spacing(6);

                    list = list.push(
                        mouse_area(
                            container(card)
                                .padding(Padding::from([12.0 + (1.0 - entrance) * 6.0, 14.0]))
                                .width(Length::Fill)
                                .style(move |theme| {
                                    idea_card(theme, hovered, highlight, index)
                                }),
                        )
                        .on_enter(Message::CardHovered(idea.id.clone()))
                        .on_exit(Message::CardUnhovered),
                    );
                }

                scrollable(list)
                    .height(Length::Fill)
                    .style(scrollable_style)
                    .into()
            }
        }
        Tab::Trash => {
            let ideas = state.visible_trash();

            if ideas.is_empty() {
                empty_hint("Trash is empty. Deleted ideas land here.")
            } else {
                let mut list = column![].spacing(8);

                for idea in ideas {
                    let card = column![
                        text(&idea.text)
                            .width(Length::Fill)
                            .color(Color::from_rgb(0.72, 0.73, 0.78)),
                        row![
                            Space::new().width(Length::Fill),
                            icon_button("Restore", Message::RestoreIdea(idea.id.clone())),
                            icon_button(
                                "Delete forever",
                                Message::DeletePermanently(idea.id.clone())
                            ),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center),
                    ]
                    .spacing(6);

                    list = list.push(
                        container(card)
                            .padding(12)
                            .width(Length::Fill)
                            .style(trash_card),
                    );
                }

                column![
                    scrollable(list).height(Length::Fill).style(scrollable_style),
                    button(text("Empty Trash").size(14))
                        .on_press(Message::EmptyTrash)
                        .style(button::danger)
                        .padding(Padding::from([8, 16])),
                ]
                .spacing(8)
                .into()
            }
        }
    };

    let footer = row![
        text(format!(
            "{} idea{}",
            state.ideas.len(),
            if state.ideas.len() == 1 { "" } else { "s" }
        ))
        .size(12)
        .color(Color::from_rgb(0.5, 0.51, 0.58)),
        Space::new().width(Length::Fill),
        if state.copied.is_some() {
            text("Copied to clipboard")
                .size(12)
                .color(Color::from_rgb(0.55, 0.7, 0.9))
        } else {
            text(if state.save_failed {
                "Could not save to disk"
            } else {
                "Saved automatically"
            })
            .size(12)
            .color(if state.save_failed {
                Color::from_rgb(0.9, 0.4, 0.4)
            } else {
                Color::from_rgb(0.45, 0.7, 0.5)
            })
        },
        button(text("Settings").size(12))
            .on_press(Message::ToggleSettings)
            .padding(Padding::from([4, 8]))
            .style(button::text),
    ]
    .align_y(Alignment::Center);

    let page = column![
        row![
            text("RustyMind")
                .size(28)
                .font(Font {
                    weight: iced::font::Weight::Bold,
                    ..Font::default()
                })
                .color(Color::from_rgb(0.83, 0.84, 0.9).scale_alpha(reveal)),
            Space::new().width(Length::Fill),
            button(text("Quick capture").size(12))
                .on_press(Message::QuickCapture)
                .padding(Padding::from([5, 10]))
                .style(button::secondary),
            button(text("×").size(16))
                .on_press(Message::HideWindow)
                .padding(Padding::from([2, 10]))
                .style(button::text),
        ]
        .align_y(Alignment::Center),
        tabs,
        search,
        add_row,
        list,
        footer,
    ]
    .spacing(14)
    .padding(20)
    .width(Length::Fill)
    .height(Length::Fill);

    let page = container(page)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(page_background);

    if state.settings.show_settings {
        stack([page.into(), settings_view(state)]).into()
    } else {
        page.into()
    }
}

/// The capture box on its own, opened with Shift+Ctrl+T.
fn compact_view(state: &AppState, reveal: f32) -> Element<'_, Message> {
    let heading = row![
        text("New idea")
            .size(18)
            .font(Font {
                weight: iced::font::Weight::Semibold,
                ..Font::default()
            })
            .color(Color::from_rgb(0.83, 0.84, 0.9).scale_alpha(reveal)),
        Space::new().width(Length::Fill),
        button(text("Open list").size(11))
            .on_press(Message::GoFull)
            .padding(Padding::from([4, 10]))
            .style(button::secondary),
        text("Enter to save  ·  Esc to hide")
            .size(11)
            .color(Color::from_rgb(0.45, 0.46, 0.53).scale_alpha(reveal)),
    ]
    .spacing(8)
    .align_y(Alignment::Center);

    let page = column![
        heading,
        idea_input(state, 18),
        text(if state.save_failed {
            "Could not save to disk"
        } else if state.ideas.is_empty() {
            "Captured ideas stay ready in the tray."
        } else {
            ""
        })
        .size(11)
        .color(Color::from_rgb(0.45, 0.46, 0.53).scale_alpha(reveal)),
    ]
    .spacing(12)
    .padding(Padding::from([16, 18]))
    .width(Length::Fill);

    container(center(page))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(page_background)
        .into()
}

/// The idea text box with its Add button.
fn idea_input(state: &AppState, size: u32) -> Element<'_, Message> {
    row![
        TextInput::new("Type an idea, press Enter...", &state.new_idea)
            .id(INPUT_ID)
            .on_input(Message::IdeaInput)
            .on_submit(Message::AddIdea)
            .padding(12)
            .size(size)
            .width(Length::Fill),
        button(text("Add").size(size))
            .on_press(Message::AddIdea)
            .padding(Padding::from([12, 20]))
            .style(button::primary),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

fn tab_button(
    label: &'static str,
    tab: Tab,
    current: Tab,
    count: usize,
) -> Element<'static, Message> {
    let selected = tab == current;

    button(
        text(format!("{label} ({count})"))
            .size(14)
            .color(if selected {
                Color::WHITE
            } else {
                Color::from_rgb(0.6, 0.61, 0.68)
            }),
    )
    .on_press(Message::TabSelected(tab))
    .padding(Padding::from([6, 14]))
    .style(move |theme, status| {
        if selected {
            button::primary(theme, status)
        } else {
            button::secondary(theme, status)
        }
    })
    .into()
}

fn icon_button(label: &'static str, message: Message) -> Element<'static, Message> {
    button(text(label).size(12))
        .on_press(message)
        .padding(Padding::from([4, 8]))
        .style(button::text)
        .into()
}

fn empty_hint(message: &'static str) -> Element<'static, Message> {
    center_x(
        text(message)
            .size(14)
            .color(Color::from_rgb(0.5, 0.51, 0.58)),
    )
    .height(Length::Fill)
    .into()
}

fn page_background(theme: &Theme) -> container::Style {
    let palette = theme.extended_palette();

    container::Style {
        background: Some(Background::Color(palette.background.base.color)),
        text_color: Some(palette.background.base.text),
        ..container::Style::default()
    }
}

fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

fn lerp_color(from: Color, to: Color, t: f32) -> Color {
    let [fr, fg, fb, fa] = from.into_linear();
    let [tr, tg, tb, ta] = to.into_linear();
    let lerp = |a: f32, b: f32| a + (b - a) * t;

    Color::from_linear_rgba(
        lerp(fr, tr),
        lerp(fg, tg),
        lerp(fb, tb),
        lerp(fa, ta),
    )
}

fn idea_card(
    theme: &Theme,
    hovered: bool,
    highlight: f32,
    index: usize,
) -> container::Style {
    let palette = theme.extended_palette();
    let accent = palette.primary.strong.color;

    // Alternating tints keep long lists readable.
    let base = if index % 2 == 0 {
        palette.background.weak.color
    } else {
        lerp_color(
            palette.background.weak.color,
            palette.background.base.color,
            0.45,
        )
    };

    let background = if hovered {
        lerp_color(base, accent, 0.14)
    } else {
        base
    };

    container::Style {
        background: Some(Background::Color(background)),
        text_color: Some(palette.background.weak.text),
        border: Border {
            color: lerp_color(
                lerp_color(palette.background.strong.color, accent, 0.25),
                accent,
                highlight.max(if hovered { 0.55 } else { 0.0 }),
            ),
            width: 1.0,
            radius: 10.0.into(),
        },
        shadow: if hovered {
            iced::Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.25),
                offset: iced::Vector::new(0.0, 2.0),
                blur_radius: 8.0,
            }
        } else {
            iced::Shadow::default()
        },
        ..container::Style::default()
    }
}

fn trash_card(theme: &Theme) -> container::Style {
    let palette = theme.extended_palette();

    container::Style {
        background: Some(Background::Color(palette.background.weaker.color)),
        text_color: Some(palette.background.weaker.text),
        border: Border {
            color: palette.background.strong.color,
            width: 1.0,
            radius: 8.0.into(),
        },
        ..container::Style::default()
    }
}

fn scrollable_style(
    theme: &Theme,
    status: scrollable::Status,
) -> scrollable::Style {
    scrollable::default(theme, status)
}

fn subscription(state: &AppState) -> Subscription<Message> {
    // Always request frames so the animation loop keeps ticking,
    // the reveal fade progresses, and state.now stays current.
    let activations = {
        #[cfg(windows)]
        {
            single::listen().map(|_| Message::Activated)
        }
        #[cfg(not(windows))]
        {
            Subscription::none()
        }
    };

    Subscription::batch([
        iced::event::listen_with(keyboard_message),
        hotkey::listen(state.settings.values.hotkeys.clone()).map(Message::Hotkey),
        tray::listen().map(Message::TrayAction),
        activations,
        window::close_requests().map(Message::CloseRequested),
        window::frames().map(Message::Tick),
    ])
}

fn keyboard_message(
    event: iced::Event,
    _status: iced::event::Status,
    _window: window::Id,
) -> Option<Message> {
    match event {
        iced::Event::Keyboard(keyboard_event) => {
            Some(Message::KeyPressed(keyboard_event))
        }
        _ => None,
    }
}

/// Opens the list window, since a daemon starts with none, then applies the
/// saved window state to it.
fn boot() -> (AppState, Task<Message>) {
    let mut state = AppState::load();
    let toggle = state.sync_decorations();

    let mut settings = window::Settings {
        size: FULL_SIZE,
        min_size: Some(MIN_SIZE),
        position: Position::Centered,
        exit_on_close_request: false,
        icon: icon::window_icon(),
        visible: !state.settings.values.compact_on_launch,
        decorations: !toggle,
        ..window::Settings::default()
    };

    if !state.settings.values.compact_on_launch {
        // The capture window takes the small size for itself.
        settings.size = state.full_size;
    }

    let (id, open) = window::open(settings);
    state.list_window = Some(id);

    let mut work = vec![open.discard()];

    if state.settings.values.split_windows {
        let capture = window::Settings {
            size: COMPACT_SIZE,
            position: Position::Centered,
            resizable: false,
            decorations: state.settings.values.decorations,
            exit_on_close_request: false,
            icon: icon::window_icon(),
            visible: false,
            ..window::Settings::default()
        };

        let (capture_id, open_capture) = window::open(capture);
        state.capture_window = Some(capture_id);
        work.push(open_capture.discard());
    }

    if state.settings.values.compact_on_launch && !state.split() {
        work.push(set_compact(id, true, state.full_size));
    }

    (state, Task::batch(work))
}

fn main() -> iced::Result {
    // A second launch just asks the running copy to come forward.
    #[cfg(windows)]
    if !single::claim() {
        return Ok(());
    }

    iced::daemon(boot, update, view)
        .title("RustyMind")
        .subscription(subscription)
        .theme(|_: &AppState, _: window::Id| Theme::TokyoNightStorm)
        .run()
}