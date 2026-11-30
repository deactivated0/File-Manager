<div align="center">

<img src="assets/file-manager.png" alt="File Manager for Linux — native Wayland file manager written in Rust" width="128" height="128">

# File Manager

**A fast, native Wayland file manager for Linux — written in Rust with Iced.**

No GTK. No Qt. No XWayland. No Electron. Just a single small binary that opens instantly.

[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)
[![Language: Rust](https://img.shields.io/badge/Language-Rust-orange.svg)](https://www.rust-lang.org/)
[![Toolkit: Iced 0.14](https://img.shields.io/badge/Toolkit-Iced%200.14-blue.svg)](https://iced.rs/)
[![Platform: Linux / Wayland](https://img.shields.io/badge/Platform-Linux%20%7C%20Wayland-2ea44f.svg)](#platform-support)
[![Version](https://img.shields.io/badge/Version-0.2.0-informational.svg)](https://github.com/deactivated0/File-Manager/releases)
[![Build: cargo](https://img.shields.io/badge/Build-cargo%20build%20--release-black.svg)](#build-from-source)
[![PRs Welcome](https://img.shields.io/badge/PRs-welcome-brightgreen.svg)](#contributing)

[Features](#features) · [Screenshots](#screenshots) · [Install](#installation) · [Shortcuts](#keyboard-shortcuts) · [Architecture](#architecture) · [FAQ](#faq)

</div>

---

## Overview

**File Manager** is a lightweight, keyboard-friendly **Linux file manager** built for modern **Wayland** desktops. It is a native **Rust** application built on the **Iced** GUI toolkit with the `tiny-skia` software renderer and its own window chrome, so it runs on minimalist compositors such as **labwc**, **sway**, **Hyprland**, **river**, and **Wayfire** without pulling in a GNOME or KDE desktop stack.

It is designed for people who want a **fast file explorer** that starts in milliseconds, idles at a low memory footprint, and handles real file work: tabs, split panes, drag and drop, search, tags, previews, Trash restore, and built-in **ZIP** and **7z archive** creation and extraction.

If you are searching for a **Wayland-native alternative to Nautilus, Dolphin, Thunar, PCManFM, Nemo, or Thunar on a tiling window manager**, this is it.

### Why File Manager?

| | |
| --- | --- |
| ⚡ **Instant startup** | Window on screen in ~0.25 s from a release build on the reference machine. |
| 🪶 **Low footprint** | ~26 MiB proportional memory at rest; 9 threads; no webview, no Electron. |
| 🧩 **Zero desktop dependencies** | No GTK, Qt, XWayland, D-Bus daemon or Quickshell runtime required. |
| 🎨 **Original artwork** | Custom SVG icon set, light and dark palettes, and its own title bar. |
| 🗜️ **Archives built in** | Create and extract **ZIP** and **AES-encrypted 7z** without external binaries. |
| ⌨️ **Keyboard first** | Full shortcut map, command palette, and path entry with `Ctrl+L`. |

---

## Features

### Browsing and navigation

- **Tabs** — open, switch, and close tabs; each tab remembers its primary folder between sessions.
- **Four view modes** — Grid, List, Compact, and Columns (macOS-style cascading columns with single-click navigation). All four scroll continuously.
- **Split panes** — side-by-side or top-and-bottom, for copy and move workflows.
- **Breadcrumbs and path entry** — click any crumb, or press `Ctrl+L` to type a path, `~`, or a `file://` URI.
- **History** — back, forward, and up, per pane.
- **Places sidebar** — Home, Recent, Gallery, Trash, and your standard user folders.
- **Storage view** — mounted Linux volumes with usage bars.
- **Tags and pinned folders** — categorize files across directories and jump to pinned locations.
- **Recursive search and view filter** — search the current folder tree, or filter the visible rows only.
- **Command palette** — `Ctrl+Shift+P` for every action, searchable.

### File operations

- **Copy, cut, paste, rename, delete** — with a progress notice and cancellation.
- **Drag and drop** — between panes and onto folders; hold `Shift` while dropping to **move** instead of copy.
- **Trash with restore** — move items to Trash and restore them to their original path. `Shift+Delete` permanently deletes after confirmation.
- **Clipboard interoperability** — exchanges local paths and file URIs as text with other Wayland applications.

### Preview and inspection

- **Inspector panel** (`Ctrl+I`) with metadata, tags, and a Preview tab.
- **Images** — PNG, JPEG, GIF, WebP, BMP, ICO, and SVG.
- **Text** — UTF-8 text and formatted **Markdown**.
- **Archives** — browse an archive's member list without extracting it.

### Archives

| Format | Create | Extract | Encryption |
| --- | :---: | :---: | --- |
| **7z** | ✅ `Ctrl+Shift+Z` | ✅ `Ctrl+Shift+E` | AES-256 password |
| **ZIP** | ✅ context menu | ✅ | — |

Extraction stages files in a private temporary folder and publishes the result only after success, so a failed extraction never leaves a half-written directory. Existing paths are preserved on conflict. Limits: 200,000 members and 64 GiB of expanded data.

### Personalization

- **System / Light / Dark** appearance with a hand-tuned palette for each.
- **Workspace background images**.
- **Remappable shortcuts**.
- Preferences are written by a background writer, so saving never blocks input.

---

## Screenshots

<div align="center">

**Dark theme**

<img src="assets/screenshot-dark.png" alt="File Manager dark theme showing a Rust source folder in grid view" width="920">

**Light theme**

<img src="assets/screenshot-light.png" alt="File Manager light theme showing a Rust source folder in grid view" width="920">

</div>

---

## Installation

### Requirements

| Component | Requirement |
| --- | --- |
| OS | Linux with a **Wayland** compositor |
| Rust | **1.93** or newer (edition 2024) |
| Libraries | `wayland`, `libxkbcommon`, `fontconfig` |
| Linker | A native linker (`base-devel` on Arch-based systems) |
| Optional | `xdg-utils` — to open files with their default desktop applications |

### Arch Linux / Artix Linux

```bash
sudo pacman -S --needed base-devel rust wayland libxkbcommon fontconfig xdg-utils
```

### Debian / Ubuntu

```bash
sudo apt install build-essential pkg-config libwayland-dev libxkbcommon-dev \
  libfontconfig-dev xdg-utils
```

### Fedora

```bash
sudo dnf install gcc make pkgconf-pkg-config wayland-devel libxkbcommon-devel \
  fontconfig-devel xdg-utils
```

### Build from source

```bash
git clone https://github.com/deactivated0/File-Manager.git
cd File-Manager
cargo build --locked --release
```

The binary is written to `target/release/file-manager`.

### Install for the current user

```bash
install -Dm755 target/release/file-manager "$HOME/.local/bin/file-manager"
install -Dm644 assets/file-manager.png \
  "$HOME/.local/share/icons/hicolor/512x512/apps/io.github.deactivated0.FileManager.png"
install -Dm644 packaging/io.github.deactivated0.FileManager.desktop \
  "$HOME/.local/share/applications/io.github.deactivated0.FileManager.desktop"
update-desktop-database "$HOME/.local/share/applications" 2>/dev/null || true
```

Make sure `$HOME/.local/bin` is in your session's `PATH`.

### Set as the default folder handler

```bash
xdg-mime default io.github.deactivated0.FileManager.desktop inode/directory
```

---

## Usage

```bash
file-manager                     # open the restored session
file-manager ~/Downloads         # open a folder
file-manager ~/Documents ~/Pictures   # open one tab per folder
file-manager --version
```

### Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+T` | New tab |
| `Ctrl+L` | Edit path / address bar |
| `Ctrl+I` | Toggle inspector |
| `Ctrl+Shift+P` | Command palette |
| `Ctrl+Shift+Z` | Create 7z archive |
| `Ctrl+Shift+E` | Extract archive |
| `Ctrl+C` / `Ctrl+X` / `Ctrl+V` | Copy / cut / paste |
| `F3` | Toggle split view |
| `Shift+Delete` | Permanently delete (asks first) |
| `↑` / `↓` / `Enter` | Move selection / open |
| `Ctrl+click` / `Shift+click` | Toggle selection / select range |

### Environment variables

| Variable | Values | Effect |
| --- | --- | --- |
| `FILE_MANAGER_APPEARANCE` | `dark`, `light` | Overrides appearance when the preference is **System** |

Preferences live in `${XDG_CONFIG_HOME:-~/.config}/file-manager/preferences.json`.

---

## Desktop integration

### labwc

Add a key binding inside the existing `<keyboard>` element of `~/.config/labwc/rc.xml`:

```xml
<keybind key="W-e">
  <action name="Execute" command="file-manager" />
</keybind>
```

Use the app ID `io.github.deactivated0.FileManager` for window rules and taskbar matching.

### Quickshell

Copy [`packaging/quickshell/FileManagerButton.qml`](packaging/quickshell/FileManagerButton.qml) into your bar components and add:

```qml
FileManagerButton {
    directory: Quickshell.env("HOME") + "/Downloads"
    appearance: "dark"
}
```

`directory`, `appearance`, and `executable` are optional. Set `executable` to an absolute path if `$HOME/.local/bin` is not on your session `PATH`.

### Other compositors

File Manager is a plain `xdg-shell` client and works on sway, Hyprland, river, Wayfire, KDE Plasma Wayland, and GNOME Wayland. It never needs XWayland.

---

## Architecture

| Path | Responsibility |
| --- | --- |
| `src/main.rs` | Entry point, CLI arguments, window setup |
| `src/app.rs` | Application state, messages, sessions, preferences |
| `src/ui.rs` | Views, widgets, palettes, and styling |
| `src/item_widget.rs` | Custom virtualized file item widget |
| `src/viewport.rs` | Visible-row calculation for large folders |
| `src/storage.rs` | Filesystem scanning, metadata, mounts, transfers |
| `src/jobs.rs` | Background workers for scans and file operations |
| `src/archive.rs` | ZIP and 7z creation and staged extraction |
| `src/preview.rs` | Image and text preview generation |
| `src/icons.rs` | Embedded SVG icon lookup |
| `src/session.rs` | Iced executor used by the app |

**Design notes**

- Directory scans and sorting run on background workers; starting a new scan cancels the previous scan for that pane.
- The file views build widgets only for visible rows and their immediate neighbours, so a 25,000-file folder stays responsive.
- Grid thumbnails decode near the viewport instead of up front.
- The UI is a software-rendered Iced application, so there is no GPU-specific rendering requirement.

---

## Performance

Release builds of 0.1.0 and 0.2.0, measured on the same headless Weston desktop with a 25,000-file folder in List view. Values are medians of three runs; the pointer workload sent 180 motion events at roughly 120 Hz.

| Measurement | 0.1.0 | 0.2.0 |
| --- | ---: | ---: |
| Proportional memory at rest | 32.8 MiB | **25.6 MiB** |
| Active process threads | 14 | **9** |
| CPU time during pointer workload | 70 ticks | **30 ticks** |

---

## Platform support

- **Supported:** browsing local directories, mounted volumes, and archives on Wayland.
- **Not included:** Windows shell extensions, WSL integration, provider-specific cloud controls, and integrated Git commands.
- Network and cloud folders work once mounted locally.
- PDF and office documents open in the desktop's associated applications.

---

## Theming

Colors are defined by the `palette()` function in `src/ui.rs`. Every dark entry has a paired light value, so editing one theme never changes the other. The dark palette:

```rust
0x1f1f1f, 0x181818, 0x2c2c2c, 0x181818, 0x303030, 0xe6e6e6, 0xa0a0a0, 0x2e3543,
0x333333, 0x83c7ff, 0x92cbfa, 0x112638, 0xffaba5, 0x2c2c2c, 0x181818, 0x181818,
0x1c1c1c,
```

| Slot | Role | Dark |
| --- | --- | --- |
| `shell` | Title bar, inactive tabs | `#1F1F1F` |
| `rail` | Sidebar, inspector | `#181818` |
| `surface` | Active tab, outlined buttons | `#2C2C2C` |
| `field` | Text fields | `#181818` |
| `line` | Borders, dividers | `#303030` |
| `text` | Primary text | `#E6E6E6` |
| `muted` | Secondary text | `#A0A0A0` |
| `selected` | Selection | `#333333` |
| `toolbar` | Toolbar | `#2C2C2C` |
| `nav` | Navigation bar | `#181818` |
| `content` | Address bar container, file area | `#181818` |
| `status` | Status bar | `#1C1C1C` |

---

## Contributing

Bug reports and pull requests are welcome. Before opening a PR, run the same checks CI uses:

```bash
cargo fmt --check
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

Guidelines:

- Keep the crate dependency-light; avoid adding a toolkit or a webview.
- Match the existing module layout and message-driven architecture.
- Include a short description of the user-visible change in the PR body.

---

## FAQ

**Is this a Wayland-only file manager?**
Yes. It targets Wayland compositors and does not ship an X11 backend.

**Does it need GTK, Qt, or XWayland?**
No. It builds against `wayland` and `libxkbcommon` only.

**Can it replace Nautilus or Dolphin?**
For everyday browsing, tabs, split panes, search, tags, previews, and archive work, yes. It deliberately leaves out desktop icons, cloud provider panels, and Git integration.

**Does it work with tiling window managers?**
Yes — labwc, sway, Hyprland, river, and Wayfire all work. Window rules can target the app ID `io.github.deactivated0.FileManager`.

**How large are the builds?**
The release binary is a single ~20 MB executable with debug info stripped.

**Does it support encrypted archives?**
Yes, AES-256 encrypted 7z archives can be created and extracted.

**Where are settings stored?**
`${XDG_CONFIG_HOME:-~/.config}/file-manager/preferences.json`.

---

## License

Released under the [MIT License](LICENSE). Application source and supplied artwork are MIT-licensed; dependencies keep their own licenses.

<div align="center">

**[⬆ Back to top](#file-manager)**

</div>
