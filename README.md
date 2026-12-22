<p align="center">
  <img src="docs/icon-256.png" width="128" height="128" alt="RustyMind icon">
</p>

# RustyMind

**Write down the idea before it's gone.**

You know the moment. Something clicks mid-shower, mid-commute, mid-`git rebase` — and by the time you're free to write it down, it's gone. RustyMind exists to catch those.

It's also for the other kind of forgetting: you're halfway through one task, you pause to handle something else, and when you come back the thread you dropped is nowhere to be found.

RustyMind is a small, fast, keyboard-first note catcher that lives out of your way and comes back the instant you need it. It's built in **Rust** — natively compiled, starts instantly, and stays lightweight.

## What it's for

- **Random ideas** — the good ones you get and then forget. Jot them in a second and get back to what you were doing.
- **Paused work** — the task you stopped to do something else. Leave a line behind, so the next time you come back you know exactly where you were.

Neither of those needs a full notes app. They need something that opens instantly, takes one line, and disappears.

## Light when idle

Sitting in the tray, RustyMind uses no CPU and no GPU — it's asleep until you call it.

![RustyMind idle in Task Manager: 0% GPU, 0% CPU, 79.3 MB memory](docs/idle-usage.png)

## Features

- **Instant capture from anywhere** — a global hotkey brings up a minimal capture box, even when RustyMind isn't focused. Type, press Enter, it's saved.
- **Borderless quick capture** — a small, distraction-free window with no chrome, no tray of options, just a box.
- **One window, two views** — the full list and the capture box swap in place, so you're never hunting through windows.
- **Ideas and Trash** — everything you capture is listed newest-first. Anything you delete goes to Trash and can be restored, so a stray keypress never costs you a thought.
- **Search** — filter the list as you type.
- **Copy to clipboard** — grab an idea in one click to paste it where you actually need it.
- **Rebindable hotkeys** — change the global shortcuts in Settings. Duplicate chords, or combinations Windows already owns, are rejected with a warning instead of silently doing nothing.
- **Runs in the tray** — close the window and it hides, it doesn't quit. Quit from the tray menu when you actually mean it.
- **Native and light** — built in Rust, it starts fast, sits at a few megabytes, and doesn't need an account, a sync service, or an internet connection.
- **Built-in updater** — checks this repository's releases and points you to the latest version.

## Install

Download **RustyMind-Setup-X.Y.Z.exe** from the [latest release](https://github.com/Xeno-therealone/rusty-mind/releases/latest) and run it.

The installer:

- installs to `Program Files\XenoWorx\RustyMind`
- adds a **RustyMind** entry to the Start menu with the app icon
- registers an uninstaller in Add/Remove Programs
- requires administrator rights, since it writes to Program Files

Uninstalling removes the app and its shortcuts. **Your ideas are never deleted** — they stay in your local app data folder, so reinstalling picks up where you left off.

## Using it

| Action | How |
| --- | --- |
| Quick capture from anywhere | `Ctrl+Shift+T` (default) |
| Open the full list | `Ctrl+Y` (default) |
| Add an idea | Type, press `Enter` |
| Hide without closing | `Esc` |
| Switch between Ideas and Trash | `Tab` |
| Clear the search | `Esc` while searching |
| Open Settings | The gear button, or the tray menu |
| Change the global hotkeys | Settings → Hotkeys |

Both global hotkeys are rebindable. Anything that clashes with another of your shortcuts, or with another app, is refused and the previous binding is kept.

## Where your ideas live

```
%LOCALAPPDATA%\XenoWorx\RustyMind\ideas.json
```

It's a plain JSON file. Back it up by copying it, move it to another machine to carry your list with you, or open it in a text editor — nothing is locked away in a database or uploaded anywhere.

Earlier versions kept this file in your home folder as `.rusty-mind-ideas.json`; on first launch RustyMind migrates it automatically.

## Building from source

You'll need a recent stable Rust toolchain on Windows.

```powershell
cargo build --release
```

The executable lands at `target\release\rusty-mind.exe`.

To build the installer, install [Inno Setup 6](https://jrsoftware.org/isinfo.php) and run:

```powershell
& "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe" installer\RustyMind.iss
```

The setup program is written to `dist\`.

## Project layout

| Path | What it holds |
| --- | --- |
| `src/main.rs` | The app: state, views, settings, and idea storage |
| `src/hotkey.rs` | Global hotkey registration and rebinding |
| `src/tray.rs` | Tray icon and its menu |
| `src/icon.rs` | Window and tray icon rendering |
| `src/updater.rs` | Update checks against GitHub releases |
| `installer/RustyMind.iss` | Inno Setup script |
| `build.rs`, `icon.rc` | Embeds the app icon into the executable |

## Status

v0.1.2 — early, and deliberately small. If something is missing, it's probably because the app is meant to stay out of the way.
