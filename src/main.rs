// Hide the console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use iced::widget::{
    button, center, column, container, mouse_area, opaque, operation,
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
mod theme;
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
    /// Per-row hover strength, eased towards 0 or 1 each frame.
    hover_fade: std::collections::HashMap<String, f32>,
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
    /// Which colour palette the app wears.
    theme: theme::AppTheme,
    /// Which typeface the interface uses.
    font: AppFont,
    /// Global hotkeys, in `hotkey::Hotkey::ALL` order.
    hotkeys: hotkey::Bindings,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            decorations: false,
            compact_on_launch: false,
            split_windows: true,
            theme: theme::AppTheme::default(),
            font: AppFont::default(),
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
    /// The pointer left this roster row.
    CardLeft(String),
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
    /// Starts dragging the window; the pointer must stay held.
    DragWindow(window::Id),
    /// Picks a colour palette.
    SetTheme(theme::AppTheme),
    /// Picks a typeface.
    SetFont(AppFont),
    /// Switches the settings panel between its categories.
    SettingsTab(SettingsTab),
}

/// The typeface the whole interface uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
enum AppFont {
    /// A coding face, quiet and legible; the app's default.
    #[default]
    JetBrainsMono,
    /// Share Tech, narrow and technical.
    ShareTech,
    /// Inter, a neutral interface sans.
    Inter,
    /// Noto Sans, plain and wide-coverage.
    NotoSans,
    /// Lora, a reading serif.
    Lora,
    /// Fira Code, a mono with programming ligatures.
    FiraCode,
    /// Source Code Pro, a lighter mono.
    SourceCodePro,
}

impl AppFont {
    const ALL: [AppFont; 7] = [
        AppFont::JetBrainsMono,
        AppFont::ShareTech,
        AppFont::Inter,
        AppFont::NotoSans,
        AppFont::Lora,
        AppFont::FiraCode,
        AppFont::SourceCodePro,
    ];

    fn label(self) -> &'static str {
        match self {
            AppFont::JetBrainsMono => "JetBrains Mono",
            AppFont::ShareTech => "Share Tech",
            AppFont::Inter => "Inter",
            AppFont::NotoSans => "Noto Sans",
            AppFont::Lora => "Lora",
            AppFont::FiraCode => "Fira Code",
            AppFont::SourceCodePro => "Source Code Pro",
        }
    }

    fn family(self) -> iced::font::Family {
        iced::font::Family::Name(self.label())
    }

    fn font(self) -> Font {
        Font {
            family: self.family(),
            ..Font::default()
        }
    }
}


/// A text element in the current family.
fn label<'a>(content: impl text::IntoFragment<'a>) -> iced::widget::text::Text<'a> {
    text(content).font(font_now())
}

/// The current family as a `Font`.
fn font_now() -> Font {
    use std::sync::atomic::Ordering;

    let index = ACTIVE_FONT.load(Ordering::Relaxed) as usize;

    AppFont::ALL
        .get(index)
        .copied()
        .unwrap_or_default()
        .font()
}

/// The family the current window is drawn in. Set once per view call and
/// read by `label`, so every piece of text follows the Settings choice
/// without threading a font through every helper.
static ACTIVE_FONT: std::sync::atomic::AtomicU8 =
    std::sync::atomic::AtomicU8::new(0);

/// The bundled faces, compiled into the binary so installs carry them.
const FONTS: [&[u8]; 7] = [
    include_bytes!("../fonts/JetBrainsMono.ttf"),
    include_bytes!("../fonts/ShareTech.ttf"),
    include_bytes!("../fonts/Inter.ttf"),
    include_bytes!("../fonts/NotoSans.ttf"),
    include_bytes!("../fonts/Lora.ttf"),
    include_bytes!("../fonts/FiraCode.ttf"),
    include_bytes!("../fonts/SourceCodePro.ttf"),
];

/// A category of the settings panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum SettingsTab {
    #[default]
    General,
    Appearance,
    Hotkeys,
    Updates,
}

impl SettingsTab {
    const ALL: [SettingsTab; 4] = [
        SettingsTab::General,
        SettingsTab::Appearance,
        SettingsTab::Hotkeys,
        SettingsTab::Updates,
    ];

    fn label(self) -> &'static str {
        match self {
            SettingsTab::General => "General",
            SettingsTab::Appearance => "Appearance",
            SettingsTab::Hotkeys => "Keys",
            SettingsTab::Updates => "Updates",
        }
    }
}

/// Settings state: the persisted values plus whether the panel is open.
#[derive(Debug, Clone)]
struct SettingsState {
    show_settings: bool,
    tab: SettingsTab,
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
            hover_fade: std::collections::HashMap::new(),
            now: iced::time::Instant::now(),
            settings: SettingsState {
                show_settings: false,
                tab: SettingsTab::default(),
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

    /// Eases each row's hover strength towards its target.
    fn track_hover(&mut self, dt: f32) {
        let Some(id) = self.hovered.clone() else {
            // No row is hovered: everything retracts, and each row keeps its
            // own last value so the retreat mirrors the way it arrived.
            let seen: Vec<String> = self.hover_fade.keys().cloned().collect();

            for key in seen {
                let value = self.hover_fade.get(&key).copied().unwrap_or(0.0);
                let eased = decay(value, dt);

                if eased < 0.001 {
                    self.hover_fade.remove(&key);
                } else {
                    self.hover_fade.insert(key, eased);
                }
            }

            return;
        };

        let seen: Vec<String> = self.hover_fade.keys().cloned().collect();

        for key in seen {
            if key == id {
                continue;
            }

            let value = self.hover_fade.get(&key).copied().unwrap_or(0.0);
            let eased = decay(value, dt);

            if eased < 0.001 {
                self.hover_fade.remove(&key);
            } else {
                self.hover_fade.insert(key, eased);
            }
        }

        // The hovered row eases in and settles, with a soft overshoot at the
        // end so the movement reads as a spring rather than a stop.
        let value = self.hover_fade.get(&id).copied().unwrap_or(0.0);
        self.hover_fade.insert(id, approach(value, dt));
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
            let dt = now
                .saturating_duration_since(state.now)
                .as_secs_f32()
                .min(0.1);

            state.now = now;
            state.track_cards(now);
            state.track_hover(dt);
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
        Message::DragWindow(id) => window::drag(id),
        Message::SetTheme(picked) => {
            state.settings.values.theme = picked;
            state.save();
            Task::none()
        }
        Message::SetFont(picked) => {
            state.settings.values.font = picked;
            state.save();
            Task::none()
        }
        Message::SettingsTab(tab) => {
            state.settings.tab = tab;
            Task::none()
        }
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
            if state.hovered.as_deref() != Some(id.as_str()) {
                state.hovered = Some(id);
            }
            Task::none()
        }
        Message::CardLeft(id) => {
            // Only the row that still thinks it is hovered may clear it; a
            // late exit from a row the pointer already left must not cancel
            // the row the pointer is now on.
            if state.hovered.as_deref() == Some(id.as_str()) {
                state.hovered = None;
            }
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

/// Settings panel drawn as an overlay on top of the list, split into
/// categories so each one stays short.
fn settings_view(state: &AppState) -> Element<'_, Message> {
    let p = state.settings.values.theme.palette();
    let selected = state.settings.tab;


    let body: Element<'_, Message> = match selected {
        SettingsTab::General => column![
            settings_group(p, 
                "On launch",
                settings_toggle(p, 
                    "Start minimized to tray",
                    "Open straight to the tray",
                    state.settings.values.compact_on_launch,
                    Message::SetCompactOnLaunch(!state.settings.values.compact_on_launch),
                )
                .into(),
            ),
            settings_group(p, 
                "Windows",
                settings_toggle(p, 
                    "Separate capture window",
                    "Keeps the list at the size you gave it",
                    state.settings.values.split_windows,
                    Message::SetSplitWindows(!state.settings.values.split_windows),
                )
                .into(),
            ),
        ]
        .spacing(12)
        .into(),
        SettingsTab::Appearance => {
            let mut fonts = column![].spacing(6);

            for option in AppFont::ALL {
                let active = state.settings.values.font == option;

                fonts = fonts.push(
                    button(
                        row![
                            label("Aa")
                                .size(15)
                                .font(Font {
                                    family: option.family(),
                                    ..Font::default()
                                })
                                .color(if active { p.accent } else { p.muted }),
                            label(option.label()).size(14).color(if active {
                                p.text_strong
                            } else {
                                p.text
                            }),
                            Space::new().width(Length::Fill),
                            if active {
                                label("In use").size(11).color(p.accent)
                            } else {
                                label("").size(11)
                            },
                        ]
                        .spacing(10)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Message::SetFont(option))
                    .padding(Padding::from([9, 12]))
                    .width(Length::Fill)
                    .style(move |_theme, status| {
                        let hovered =
                            matches!(status, button::Status::Hovered | button::Status::Pressed);

                        button::Style {
                            background: Some(Background::Color(if active {
                                theme::fade(p.accent, 0.12)
                            } else if hovered {
                                p.raised
                            } else {
                                Color::TRANSPARENT.into()
                            })),
                            text_color: p.text,
                            border: Border {
                                color: if active {
                                    theme::mix(p.border, p.accent, 0.7)
                                } else {
                                    p.border
                                },
                                width: 1.0,
                                radius: 14.0.into(),
                            },
                            shadow: iced::Shadow::default(),
                            snap: true,
                        }
                    }),
                );
            }

            let mut grid = column![].spacing(6);

            for option in theme::AppTheme::ALL {
                let active = state.settings.values.theme == option;
                let colors = option.palette();

                let swatch = move |color: Color| {
                    container(Space::new().width(12).height(12)).style(
                        move |_: &Theme| container::Style {
                            background: Some(Background::Color(color)),
                            border: Border {
                                radius: 4.0.into(),
                                ..Border::default()
                            },
                            ..container::Style::default()
                        },
                    )
                };

                grid = grid.push(
                    button(
                        row![
                            swatch(colors.bg),
                            swatch(colors.surface),
                            swatch(colors.accent),
                            swatch(colors.text),
                            label(option.label())
                                .size(14)
                                .color(if active { p.text_strong } else { p.text }),
                            Space::new().width(Length::Fill),
                            if active {
                                label("In use").size(11).color(p.accent)
                            } else {
                                label("").size(11)
                            },
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .on_press(Message::SetTheme(option))
                    .padding(Padding::from([10, 12]))
                    .width(Length::Fill)
                    .style(move |_theme, status| {
                        let hovered =
                            matches!(status, button::Status::Hovered | button::Status::Pressed);

                        button::Style {
                            background: Some(Background::Color(if active {
                                theme::fade(p.accent, 0.12)
                            } else if hovered {
                                p.raised
                            } else {
                                Color::TRANSPARENT.into()
                            })),
                            text_color: p.text,
                            border: Border {
                                color: if active {
                                    theme::mix(p.border, p.accent, 0.7)
                                } else {
                                    p.border
                                },
                                width: 1.0,
                                radius: 14.0.into(),
                            },
                            shadow: iced::Shadow::default(),
                            snap: true,
                        }
                    }),
                );
            }

            let decorated = state.settings.values.decorations;

            column![
                settings_group(p, "Typeface", fonts.into()),
                settings_group(p, "Theme", grid.into()),
                settings_group(p, 
                    "Window",
                    settings_toggle(p, 
                        "Window borders",
                        "Off draws RustyMind's own header",
                        decorated,
                        Message::SetDecorations(!decorated),
                    )
                    .into(),
                ),
            ]
            .spacing(12)
            .into()
        }
        SettingsTab::Hotkeys => settings_group(p, "Global hotkeys", hotkeys_section(state)).into(),
        SettingsTab::Updates => settings_group(p, "Version", updates_section(state)).into(),
    };

    let rail = column(
        SettingsTab::ALL
            .iter()
            .map(|tab| {
                let active = *tab == selected;

                button(label(tab.label()).size(13))
                    .on_press(Message::SettingsTab(*tab))
                    .padding(Padding::from([8, 12]))
                    .width(Length::Fill)
                    .style(move |_theme, status| {
                        let hovered = matches!(
                            status,
                            button::Status::Hovered | button::Status::Pressed
                        );

                        button::Style {
                            background: if active {
                                Some(Background::Color(theme::fade(p.accent, 0.16)))
                            } else if hovered {
                                Some(Background::Color(theme::fade(p.accent, 0.07)))
                            } else {
                                None
                            },
                            text_color: if active { p.accent } else { p.muted },
                            border: Border {
                                radius: 12.0.into(),
                                ..Border::default()
                            },
                            shadow: iced::Shadow::default(),
                            snap: true,
                        }
                    })
                    .into()
            })
            .collect::<Vec<_>>(),
    )
    .spacing(4)
    .width(120);

    let panel = container(
        column![
            row![
                label("Settings").size(17).color(p.text_strong),
                Space::new().width(Length::Fill),
                button(label("\u{00d7}").size(16))
                    .on_press(Message::ToggleSettings)
                    .padding(Padding::from([4, 10]))
                    .style(ghost_button(p)),
            ]
            .align_y(Alignment::Center),
            row![
                rail,
                scrollable(container(body).width(Length::Fill).padding(Padding::from([0, 4])))
                    .height(Length::Fill)
                    .width(Length::Fill)
                    .style(scrollable_style(p)),
            ]
            .spacing(16)
            .height(Length::Fill),
        ]
        .spacing(14)
        .padding(20),
    )
    .width(560)
    .height(420)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(p.raised)),
        text_color: Some(p.text),
        border: Border {
            color: p.border_strong,
            width: 1.0,
            radius: 20.0.into(),
        },
        shadow: iced::Shadow {
            color: p.shadow,
            offset: iced::Vector::new(0.0, 14.0),
            blur_radius: 44.0,
        },
        ..container::Style::default()
    });

    // A full-size dim layer catches clicks outside the panel and closes it.
    let scrim = mouse_area(
        container(Space::new().width(Length::Fill).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_: &Theme| container::Style {
                background: Some(Background::Color(theme::fade(p.bg, 0.78))),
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

/// A titled group of related settings.
fn settings_group<'a>(
    p: theme::Skin,
    title: &'static str,
    rows: Element<'a, Message>,
) -> Element<'a, Message> {
    container(column![label(title).size(11).color(p.faint), rows].spacing(10))
        .width(Length::Fill)
        .padding(Padding::from([14, 16]))
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(p.surface)),
            text_color: Some(p.text),
            border: Border {
                color: p.border,
                width: 1.0,
                radius: 14.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// A label with a short explanation and an On/Off button.
fn settings_toggle<'a>(
    p: theme::Skin,
    title: &'static str,
    detail: &'static str,
    on: bool,
    message: Message,
) -> Element<'a, Message> {
    row![
        column![
            label(title).size(14).color(p.text),
            label(detail).size(11).color(p.faint),
        ]
        .spacing(2)
        .width(Length::Fill),
        button(label(if on { "On" } else { "Off" }).size(12))
            .on_press(message)
            .padding(Padding::from([5, 16]))
            .style(move |theme, status| {
                if on {
                    accent_button(p)(theme, status)
                } else {
                    quiet_button(p)(theme, status)
                }
            }),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .into()
}

/// One row per global hotkey, each showing its chord and capturing a new one,
/// plus a reset button and any warning from the last rejected change.
fn hotkeys_section(state: &AppState) -> Element<'_, Message> {
    let p = state.settings.values.theme.palette();
    let mut items = column![].spacing(10);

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
                label(hotkey.label()).size(14).color(p.text),
                Space::new().width(Length::Fill),
                button(label(shown).size(12))
                    .on_press(if capturing {
                        Message::CancelRebind
                    } else {
                        Message::BeginRebind(*hotkey)
                    })
                    .padding(Padding::from([5, 14]))
                    .style(move |theme, status| {
                        if capturing {
                            accent_button(p)(theme, status)
                        } else {
                            quiet_button(p)(theme, status)
                        }
                    }),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );
    }

    items = items.push(
        row![
            label("Esc to cancel").size(11).color(p.faint),
            Space::new().width(Length::Fill),
            button(label("Reset to defaults").size(12))
                .on_press(Message::ResetHotkeys)
                .padding(Padding::from([5, 14]))
                .style(ghost_button(p)),
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );

    if let Some(warning) = &state.settings.warning {
        items = items.push(
            label(warning.clone())
                .size(11)
                .color(p.danger),
        );
    }

    items.into()
}

/// Version line, update button, and the result of the last check.
fn updates_section(state: &AppState) -> Element<'_, Message> {
    let p = state.settings.values.theme.palette();
    let muted = p.faint;
    let current = format!("RustyMind v{}", updater::CURRENT);

    let mut items = column![].spacing(8).push(
        row![
            label(current).size(12).color(muted),
            Space::new().width(Length::Fill),
            match state.settings.update {
                updater::UpdateStatus::Checking => button(label("Checking…").size(12))
                    .padding(Padding::from([5, 14]))
                    .style(quiet_button(p)),
                _ => button(label("Check for updates").size(12))
                    .on_press(Message::CheckUpdates)
                    .padding(Padding::from([5, 14]))
                    .style(quiet_button(p)),
            },
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    );

    match &state.settings.update {
        updater::UpdateStatus::Idle | updater::UpdateStatus::Checking => {}
        updater::UpdateStatus::UpToDate => items = items.push(
            label("You're running the latest version.").size(11).color(muted),
        ),
        updater::UpdateStatus::NoReleases => items = items.push(
            label("No releases published yet.").size(11).color(muted),
        ),
        updater::UpdateStatus::Available {
            version,
            page,
            download,
        } => {
            items = items.push(
                label(format!("Version {version} is available."))
                    .size(11)
                    .color(muted),
            );

            items = items.push(match download {
                Some(installer) => row![
                    button(label("Download and install").size(12))
                        .on_press(Message::InstallUpdate(installer.clone()))
                        .padding(Padding::from([5, 14]))
                        .style(accent_button(p)),
                    button(label("Release notes").size(12))
                        .on_press(Message::OpenRelease(page.clone()))
                        .padding(Padding::from([5, 14]))
                        .style(ghost_button(p)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
                None => row![
                    label("This release has no installer attached.")
                        .size(11)
                        .color(muted),
                    button(label("Release page").size(12))
                        .on_press(Message::OpenRelease(page.clone()))
                        .padding(Padding::from([5, 14]))
                        .style(quiet_button(p)),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            });
        }
        updater::UpdateStatus::Downloading { version } => {
            items = items.push(
                label(format!("Downloading version {version}…"))
                    .size(11)
                    .color(muted),
            );
        }
        updater::UpdateStatus::Error(message) => items = items.push(
            label(message.clone()).size(11).color(p.danger),
        ),
    }

    items.into()
}

fn view(state: &AppState, window: window::Id) -> Element<'_, Message> {
    {
        use std::sync::atomic::Ordering;
        ACTIVE_FONT.store(state.settings.values.font as u8, Ordering::Relaxed);
    }

    let now = now_seconds();
    // Fades the contents in when the window pops up.
    let reveal = state
        .revealed
        .interpolate(0.0_f32, 1.0_f32, state.now);

    // The separate capture window only ever draws the capture box.
    if Some(window) == state.capture_window {
        return compact_view(state, reveal, window);
    }

    if state.compact {
        return compact_view(state, reveal, window);
    }

    let p = state.settings.values.theme.palette();

    let count = state.visible_ideas().len();

    let heading = if state.tab == Tab::Ideas {
        format!(
            "{} idea{}",
            count,
            if count == 1 { "" } else { "s" }
        )
    } else {
        "Trash".to_owned()
    };

    let search = text_input("Search", &state.search)
        .on_input(Message::SearchInput)
        .padding(Padding::from([10, 14]))
        .size(14)
        .style(text_input_style(p))
        .width(Length::FillPortion(3));

    let toward = window;

    let toolbar = row![
        label(heading).size(22).color(p.text_strong),
        Space::new().width(Length::Fill),
        search,
        button(label("Capture").size(13))
            .on_press(Message::QuickCapture)
            .padding(Padding::from([9, 16]))
            .style(quiet_button(p)),
        button(label("\u{2699}").size(16))
            .on_press(Message::ToggleSettings)
            .padding(Padding::from([8, 12]))
            .style(ghost_button(p)),
        button(label("\u{00d7}").size(18))
            .on_press(Message::HideWindow)
            .padding(Padding::from([6, 12]))
            .style(ghost_button(p)),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let list: Element<'_, Message> = match state.tab {
        Tab::Ideas => {
            let ideas = state.visible_ideas();

            if ideas.is_empty() {
                if state.search.is_empty() {
                    empty_hint(
                        "Nothing captured yet",
                        "Drop an idea into the box above and press Enter.",
                        p,
                    )
                } else {
                    empty_hint("No matches", "Try another word, or clear the search.", p)
                }
            } else {
                let mut rows = column![].spacing(4);

                for (_index, idea) in ideas.iter().enumerate() {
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

                    let entrance = ease_out(state.card_progress(&idea.id, state.now));
                    let fade = state
                        .hover_fade
                        .get(&idea.id)
                        .copied()
                        .unwrap_or(0.0);

                    // A slim accent bar that lights up for the active row.
                    let bar_width = 3.0 + 2.0 * fade;

                    let bar = container(Space::new().width(bar_width))
                        .height(Length::Fill)
                        .style(move |_: &Theme| {
                            let strength = (fade * 0.7 + highlight).clamp(0.0, 1.0);

                            container::Style {
                                background: Some(Background::Color(theme::mix(
                                    p.border,
                                    p.accent,
                                    strength,
                                ))),
                                border: Border {
                                    radius: 2.0.into(),
                                    ..Border::default()
                                },
                                ..container::Style::default()
                            }
                        });

                    let age = age.unwrap_or_default();

                    // Copy and Delete slide in from the right as the row
                    // lights up, fading with it rather than appearing.
                    let reveal_amount = fade.max(highlight);
                    let actions_width = 96.0 * reveal_amount;

                    let trailing: Element<'_, Message> = if reveal_amount > 0.02 {
                        container(
                            row![
                                icon_button("Copy", Message::CopyIdea(idea.id.clone()), p),
                                icon_button("Delete", Message::RemoveIdea(idea.id.clone()), p),
                            ]
                            .spacing(2)
                            .align_y(Alignment::Center),
                        )
                        .width(Length::Fixed(actions_width))
                        .clip(true)
                        .into()
                    } else {
                        label(age.clone()).size(12).color(p.faint).into()
                    };

                    let body = column![
                        label(&idea.text)
                            .size(15)
                            .width(Length::Fill)
                            .color(p.text_strong.scale_alpha(0.45 + 0.55 * entrance)),
                        label(age).size(11).color(p.faint),
                    ]
                    .spacing(4)
                    .width(Length::Fill);

                    rows = rows.push(
                        mouse_area(
                            container(
                                row![bar, body, trailing]
                                    .spacing(16)
                                    .align_y(Alignment::Center),
                            )
                            .padding(Padding::from([
                                14.0 + (1.0 - entrance) * 6.0,
                                14.0 + 2.0 * fade,
                            ]))
                            .width(Length::Fill)
                            .style(move |theme| idea_row(p, fade, highlight)(theme)),
                        )
                        // The row reports its own pointer movement, so hover
                        // follows the row under the cursor exactly, however
                        // the list scrolls or the row's contents change.
                        .on_move({
                            let id = idea.id.clone();
                            move |_| Message::CardHovered(id.clone())
                        })
                        .on_exit(Message::CardLeft(idea.id.clone())),
                    );
                }

                scrollable(rows)
                    .height(Length::Fill)
                    .style(scrollable_style(p))
                    .into()
            }
        }
        Tab::Trash => {
            let ideas = state.visible_trash();

            if ideas.is_empty() {
                empty_hint(
                    "Trash is empty",
                    "Deleted ideas wait here until you empty it.",
                    p,
                )
            } else {
                let mut rows = column![].spacing(4);

                for idea in ideas {
                    let body = column![
                        label(&idea.text)
                            .size(14)
                            .width(Length::Fill)
                            .color(p.muted),
                        row![
                            icon_button("Restore", Message::RestoreIdea(idea.id.clone()), p),
                            icon_button(
                                "Delete forever",
                                Message::DeletePermanently(idea.id.clone()),
                                p
                            ),
                        ]
                        .spacing(2)
                        .align_y(Alignment::Center),
                    ]
                    .spacing(6)
                    .width(Length::Fill);

                    rows = rows.push(
                        container(body)
                            .padding(Padding::from([14, 16]))
                            .width(Length::Fill)
                            .style(trash_card(p)),
                    );
                }

                column![
                    scrollable(rows).height(Length::Fill).style(scrollable_style(p)),
                    row![
                        Space::new().width(Length::Fill),
                        button(label("Empty trash").size(13))
                            .on_press(Message::EmptyTrash)
                            .style(danger_button(p))
                            .padding(Padding::from([8, 16])),
                    ],
                ]
                .spacing(10)
                .into()
            }
        }
    };

    // Only the heading and the gap beside it drag; the buttons and search
    // keep receiving their own clicks.
    let toolbar = mouse_area(toolbar).on_press(Message::DragWindow(toward));

    let content = column![
        toolbar,
        idea_input(state, 16),
        list,
    ]
    .spacing(16)
    .padding(Padding::from([24, 28]))
    .width(Length::Fill)
    .height(Length::Fill);

    let status = if state.copied.is_some() {
        ("Copied", p.accent)
    } else if state.save_failed {
        ("Couldn't save", p.danger)
    } else {
        ("Saved", p.faint)
    };

    let sidebar = container(
        column![
            row![
                container(Space::new().width(22).height(22)).style(move |_: &Theme| {
                    container::Style {
                        background: Some(Background::Color(p.accent)),
                        border: Border {
                            radius: 6.0.into(),
                            ..Border::default()
                        },
                        ..container::Style::default()
                    }
                }),
                label("RustyMind")
                    .size(15)
                    .font(Font {
                        weight: iced::font::Weight::Bold,
                        ..font_now()
                    })
                    .color(p.text_strong.scale_alpha(reveal)),
            ]
            .spacing(10)
            .align_y(Alignment::Center),
            Space::new().height(18),
            side_button("Ideas", Tab::Ideas, state.tab, state.ideas.len(), p),
            side_button("Trash", Tab::Trash, state.tab, state.trash.len(), p),
            Space::new().height(Length::Fill),
            label(status.0).size(11).color(status.1),
        ]
        .spacing(4)
        .padding(Padding::from([20, 16]))
        .height(Length::Fill),
    )
    .width(184)
    .height(Length::Fill)
    .style(move |_: &Theme| container::Style {
        background: Some(Background::Color(p.surface)),
        text_color: Some(p.text),
        border: Border {
            color: p.border,
            width: 0.0,
            radius: 0.0.into(),
        },
        ..container::Style::default()
    });

    let page = row![sidebar, content]
        .width(Length::Fill)
        .height(Length::Fill);

    let page = container(page)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(page_background(p));

    if state.settings.show_settings {
        stack([page.into(), settings_view(state)]).into()
    } else {
        page.into()
    }
}

/// One entry in the left rail.
fn side_button(
    caption: &'static str,
    tab: Tab,
    current: Tab,
    count: usize,
    skin: theme::Skin,
) -> Element<'static, Message> {
    let selected = tab == current;

    button(
        row![
            label(caption).size(14).color(if selected {
                skin.text_strong
            } else {
                skin.muted
            }),
            Space::new().width(Length::Fill),
            label(count.to_string()).size(11).color(if selected {
                skin.accent
            } else {
                skin.faint
            }),
        ]
        .align_y(Alignment::Center),
    )
    .on_press(Message::TabSelected(tab))
    .padding(Padding::from([9, 12]))
    .width(Length::Fill)
    .style(move |_theme, status| {
        let p = skin;
        let hovered = matches!(status, button::Status::Hovered | button::Status::Pressed);

        button::Style {
            background: if selected {
                Some(Background::Color(theme::fade(p.accent, 0.16)))
            } else if hovered {
                Some(Background::Color(theme::fade(p.accent, 0.07)))
            } else {
                None
            },
            text_color: p.text,
            border: Border {
                radius: 12.0.into(),
                ..Border::default()
            },
            shadow: iced::Shadow::default(),
            snap: true,
        }
    })
    .into()
}

/// The capture box on its own, opened with Shift+Ctrl+T.
fn compact_view(
    state: &AppState,
    reveal: f32,
    window: window::Id,
) -> Element<'_, Message> {
    let p = state.settings.values.theme.palette();

    let heading = row![
        container(Space::new().width(20).height(20)).style(move |_: &Theme| {
            container::Style {
                background: Some(Background::Color(p.accent)),
                border: Border {
                    radius: 6.0.into(),
                    ..Border::default()
                },
                ..container::Style::default()
            }
        }),
        label("New idea")
            .size(15)
            .font(Font {
                weight: iced::font::Weight::Semibold,
                ..font_now()
            })
            .color(p.text_strong.scale_alpha(reveal)),
        Space::new().width(Length::Fill),
        button(label("Open list").size(12))
            .on_press(Message::GoFull)
            .padding(Padding::from([6, 12]))
            .style(ghost_button(p)),
        button(label("\u{00d7}").size(16))
            .on_press(Message::HideWindow)
            .padding(Padding::from([4, 10]))
            .style(ghost_button(p)),
    ]
    .spacing(10)
    .align_y(Alignment::Center);

    let heading = mouse_area(heading).on_press(Message::DragWindow(window));

    let note = if state.save_failed {
        ("Could not save to disk", p.danger)
    } else {
        ("Enter saves \u{00b7} Esc hides", p.faint)
    };

    let footer = row![
        label(note.0).size(11).color(note.1.scale_alpha(reveal)),
        Space::new().width(Length::Fill),
        label(if state.ideas.is_empty() {
            ""
        } else {
            "Saved to the list"
        })
        .size(11)
        .color(p.faint.scale_alpha(reveal)),
    ]
    .align_y(Alignment::Center);

    let page = column![
        heading,
        idea_input(state, 15),
        footer,
    ]
    .spacing(12)
    .padding(Padding::from([14, 16]))
    .width(Length::Fill);

    // Full-bleed: the OS window has square corners regardless, so the frame
    // fills it completely and the squareness never shows.
    container(page)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_: &Theme| container::Style {
            background: Some(Background::Color(p.bg)),
            text_color: Some(p.text),
            border: Border {
                color: p.accent,
                width: 1.0,
                radius: 0.0.into(),
            },
            ..container::Style::default()
        })
        .into()
}

/// The idea text box with its Add button.
fn idea_input(state: &AppState, size: u32) -> Element<'_, Message> {
    let p = state.settings.values.theme.palette();

    let field = TextInput::new("What's on your mind?", &state.new_idea)
        .id(INPUT_ID)
        .on_input(Message::IdeaInput)
        .on_submit(Message::AddIdea)
        .padding(Padding::from([16, 18]))
        .size(size)
        .style(move |_theme: &Theme, status: text_input::Status| {
            let focused = matches!(status, text_input::Status::Focused { .. });

            text_input::Style {
                background: Background::Color(p.surface),
                border: Border {
                    color: if focused { p.accent } else { p.border },
                    width: if focused { 1.5 } else { 1.0 },
                    radius: 16.0.into(),
                },
                icon: p.muted,
                placeholder: p.faint,
                value: p.text_strong,
                selection: theme::fade(p.accent, 0.35),
            }
        })
        .width(Length::Fill);

    row![
        field,
        button(label("Add").size(size.saturating_sub(2)))
            .on_press(Message::AddIdea)
            .padding(Padding::from([16, 24]))
            .style(accent_button(p)),
    ]
    .spacing(10)
    .align_y(Alignment::Center)
    .into()
}

fn text_input_style(
    skin: theme::Skin,
) -> impl Fn(&Theme, text_input::Status) -> text_input::Style {
    move |_theme, status| {
        let p = skin;

        let (border_color, focused) = match status {
            text_input::Status::Focused { .. } => (p.accent, true),
            text_input::Status::Hovered => (p.border_strong, false),
            _ => (p.border, false),
        };

        text_input::Style {
            background: Background::Color(p.surface),
            border: Border {
                color: border_color,
                width: if focused { 1.5 } else { 1.0 },
                radius: 14.0.into(),
            },
            icon: p.muted,
            placeholder: p.faint,
            value: p.text_strong,
            selection: theme::fade(p.accent, 0.35),
        }
    }
}

/// The theme's accent as a solid button, darkening on hover and press.
fn accent_button(
    skin: theme::Skin,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let p = skin;

        let background = match status {
            button::Status::Hovered => theme::mix(p.accent, p.on_accent, 0.12),
            button::Status::Pressed => theme::mix(p.accent, p.on_accent, 0.2),
            button::Status::Disabled => theme::fade(p.accent, 0.4),
            button::Status::Active => p.accent,
        };

        button::Style {
            background: Some(Background::Color(background)),
            text_color: if status == button::Status::Disabled {
                theme::fade(p.on_accent, 0.5)
            } else {
                p.on_accent
            },
            border: Border {
                radius: 14.0.into(),
                ..Border::default()
            },
            shadow: iced::Shadow::default(),
            snap: true,
        }
    }
}

/// A quiet outlined button for secondary actions.
fn quiet_button(
    skin: theme::Skin,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let p = skin;
        let lit = matches!(status, button::Status::Hovered | button::Status::Pressed);

        button::Style {
            background: Some(Background::Color(if lit {
                theme::fade(p.accent, 0.12)
            } else {
                p.surface
            })),
            text_color: if lit { p.text_strong } else { p.text },
            border: Border {
                color: if lit {
                    theme::mix(p.border, p.accent, 0.6)
                } else {
                    p.border
                },
                width: 1.0,
                radius: 14.0.into(),
            },
            shadow: iced::Shadow::default(),
            snap: true,
        }
    }
}

/// Borderless text button for tertiary actions.
fn ghost_button(
    skin: theme::Skin,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let p = skin;
        let lit = matches!(status, button::Status::Hovered | button::Status::Pressed);

        button::Style {
            background: lit.then(|| Background::Color(theme::fade(p.accent, 0.12))),
            text_color: if lit { p.text_strong } else { p.muted },
            border: Border {
                radius: 14.0.into(),
                ..Border::default()
            },
            shadow: iced::Shadow::default(),
            snap: true,
        }
    }
}

fn danger_button(
    skin: theme::Skin,
) -> impl Fn(&Theme, button::Status) -> button::Style {
    move |_theme, status| {
        let p = skin;
        let lit = matches!(status, button::Status::Hovered | button::Status::Pressed);

        button::Style {
            background: Some(Background::Color(if lit {
                theme::fade(p.danger, 0.16)
            } else {
                p.surface
            })),
            text_color: p.danger,
            border: Border {
                color: theme::fade(p.danger, 0.4),
                width: 1.0,
                radius: 14.0.into(),
            },
            shadow: iced::Shadow::default(),
            snap: true,
        }
    }
}


fn icon_button(
    caption: &'static str,
    message: Message,
    skin: theme::Skin,
) -> Element<'static, Message> {
    button(label(caption).size(12))
        .on_press(message)
        .padding(Padding::from([4, 8]))
        .style(ghost_button(skin))
        .into()
}

/// The state a list shows when it has nothing in it.
fn empty_hint(
    message: &'static str,
    detail: &'static str,
    skin: theme::Skin,
) -> Element<'static, Message> {
    center(
        column![
            label(message).size(15).color(skin.text),
            label(detail).size(12).color(skin.faint),
        ]
        .spacing(6)
        .align_x(Alignment::Center),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

fn page_background(
    skin: theme::Skin,
) -> impl Fn(&Theme) -> container::Style {
    move |_theme| container::Style {
        background: Some(Background::Color(skin.bg)),
        text_color: Some(skin.text),
        ..container::Style::default()
    }
}

/// Eases a value towards 1 with a gentle overshoot that settles back, giving
/// the come-in the feel of a spring.
fn approach(value: f32, dt: f32) -> f32 {
    const RATE: f32 = 14.0;
    const OVERSHOOT: f32 = 1.12;

    let target = if value < 0.92 { OVERSHOOT } else { 1.0 };
    let next = value + (target - value) * (dt * RATE).clamp(0.0, 1.0);

    if next < 1.0 && (1.0 - next).abs() < 0.004 {
        1.0
    } else {
        next.min(1.0)
    }
}

/// Eases a value back towards 0 at the same pace, so leaving mirrors arriving.
fn decay(value: f32, dt: f32) -> f32 {
    const RATE: f32 = 14.0;
    let next = value - value * (dt * RATE).clamp(0.0, 1.0);

    if next < 0.004 { 0.0 } else { next }
}

fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(3)
}

/// Notebook-like card: a quiet surface with a fine hairline that takes the
/// accent colour while hovered or freshly added.

/// A flat list row rather than a boxed card: the list reads as one surface,
/// and only the hovered or freshly added row lifts.
fn idea_row(
    skin: theme::Skin,
    hover: f32,
    highlight: f32,
) -> impl Fn(&Theme) -> container::Style {
    move |_theme| {
        let lit = (hover * 0.09).max(highlight * 0.14);

        container::Style {
            background: if lit > 0.001 {
                Some(Background::Color(theme::fade(skin.accent, lit)))
            } else {
                None
            },
            text_color: Some(skin.text),
            border: Border {
                radius: 10.0.into(),
                ..Border::default()
            },
            shadow: iced::Shadow {
                color: theme::fade(skin.shadow, hover),
                offset: iced::Vector::new(0.0, 2.0 + 2.0 * hover),
                blur_radius: 10.0 * hover,
            },
            ..container::Style::default()
        }
    }
}

fn trash_card(skin: theme::Skin) -> impl Fn(&Theme) -> container::Style {
    move |_theme| {
    let p = skin;

    container::Style {
        background: Some(Background::Color(p.surface)),
        text_color: Some(p.muted),
        border: Border {
            color: p.border,
            width: 1.0,
            radius: 12.0.into(),
        },
        ..container::Style::default()
    }
    }
}

fn scrollable_style(
    skin: theme::Skin,
) -> impl Fn(&Theme, scrollable::Status) -> scrollable::Style {
    move |_theme, _status| {
    let p = skin;
    let rail = scrollable::Rail {
        background: None,
        border: Border::default(),
        scroller: scrollable::Scroller {
            background: Background::Color(theme::fade(p.border_strong, 0.55)),
            border: Border {
                radius: 4.0.into(),
                width: 0.0,
                color: Color::TRANSPARENT,
            },
        },
    };

    let empty_rail = scrollable::Rail {
        background: None,
        border: Border::default(),
        scroller: scrollable::Scroller {
            background: Background::from(Color::TRANSPARENT),
            border: Border::default(),
        },
    };

    scrollable::Style {
        container: container::Style::default(),
        vertical_rail: rail,
        horizontal_rail: empty_rail,
        gap: None,
        auto_scroll: scrollable::AutoScroll {
            background: Background::Color(p.surface),
            border: Border {
                color: p.border,
                width: 1.0,
                radius: 8.0.into(),
            },
            shadow: iced::Shadow::default(),
            icon: p.text,
        },
    }
    }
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

    // A hover in flight needs frequent frames; once it settles the tick goes
    // away again, so an idle window still costs nothing.
    let animating = state
        .hover_fade
        .values()
        .any(|value| *value > 0.002 && *value < 0.998);

    let frames = if animating {
        Subscription::batch([
            window::frames().map(Message::Tick),
            iced::time::every(std::time::Duration::from_millis(16))
                .map(|_| Message::Tick(iced::time::Instant::now())),
        ])
    } else {
        window::frames().map(Message::Tick)
    };

    Subscription::batch([
        iced::event::listen_with(keyboard_message),
        hotkey::listen(state.settings.values.hotkeys.clone()).map(Message::Hotkey),
        tray::listen().map(Message::TrayAction),
        activations,
        window::close_requests().map(Message::CloseRequested),
        frames,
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

    let startup_font = load_data().settings.font;

    let mut daemon = iced::daemon(boot, update, view);

    for font in FONTS {
        daemon = daemon.font(font);
    }

    let daemon = daemon.default_font(startup_font.font());

    daemon
        .title(|state: &AppState, _: window::Id| {
            format!("RustyMind · {}", state.settings.values.theme.label())
        })
        .subscription(subscription)
        .theme(|state: &AppState, _: window::Id| state.settings.values.theme.iced())
        .run()
}