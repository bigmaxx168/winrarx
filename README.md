<p align="center">
  <img src="docs/icon.png?v=2" width="112" height="112" alt="WinrarX">
</p>

<h1 align="center">WinrarX - Archive Manager in Rust</h1>

<p align="center">
  <b>A WinRAR-style archive manager for Windows &mdash; one native executable, no toolkit, no runtime, no telemetry.</b>
</p>

<p align="center">
  <a href="https://github.com/bigmaxx168/WinrarX/releases/latest"><img src="https://img.shields.io/badge/Download-Windows%20installer-2ea44f?style=for-the-badge&logo=windows11&logoColor=white" alt="Download for Windows"></a>
  <a href="https://github.com/bigmaxx168/WinrarX/releases"><img src="https://img.shields.io/badge/releases-all%20versions-555?style=for-the-badge" alt="All releases"></a>
</p>

<p align="center">
  <a href="https://github.com/bigmaxx168/WinrarX/releases/latest/download/WinrarX-Setup.exe"><img src="https://img.shields.io/badge/per--user%20setup-no%20admin-2ea44f?style=flat-square&logo=windows11&logoColor=white" alt="Per-user installer"></a>
  <a href="https://github.com/bigmaxx168/WinrarX/releases/latest/download/WinrarX-Setup-machine.exe"><img src="https://img.shields.io/badge/machine--wide%20setup-all%20users-1f6feb?style=flat-square&logo=windows11&logoColor=white" alt="Machine-wide installer"></a>
  <a href="https://github.com/bigmaxx168/WinrarX/releases/latest/download/WinrarX-portable.zip"><img src="https://img.shields.io/badge/portable-single%20exe-555?style=flat-square&logo=windows11&logoColor=white" alt="Portable build"></a>
</p>

<p align="center">
  <a href="#requirements"><img src="https://img.shields.io/badge/platform-Windows%2010%20%7C%2011-0078D6?logo=windows&logoColor=white" alt="Platform"></a>
  <a href="#building-from-source"><img src="https://img.shields.io/badge/built%20with-Rust-dea584?logo=rust&logoColor=white" alt="Built with Rust"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="License"></a>
  <a href="#privacy"><img src="https://img.shields.io/badge/telemetry-none-informational" alt="No telemetry"></a>
</p>

![WinrarX, light theme](docs/screenshot-light.png?v=2)

WinrarX is a complete archive manager for Windows that recreates the classic
WinRAR workflow in a modern, self-contained program. It browses the file system
in a folder tree and a details list, opens archives in place, and gives you the
same commands you already know — Add, Extract To, Test, View, Delete, Find,
Wizard, Info and Repair — as a native toolbar with captions, just like the
original.

Everything is implemented directly against the Win32 API in Rust. There is no
Electron, no Qt, no .NET runtime and no bundled framework: the release binary is
a single ~1.4 MB `.exe` that starts instantly, uses the Windows controls you
expect, and draws its own interface on top of them. The toolbar buttons, list
icons and application icon are produced by the program itself, so the executable
can be copied anywhere and still looks complete.

---

## Contents

- [Why it exists](#why-it-exists)
- [Screenshots](#screenshots)
- [Features](#features)
- [Supported formats](#supported-formats)
- [Requirements](#requirements)
- [Installing](#installing)
- [Making WinrarX the default](#making-winrarx-the-default)
- [Keyboard shortcuts](#keyboard-shortcuts)
- [Building from source](#building-from-source)
- [Project structure](#project-structure)
- [Design notes](#design-notes)
- [Limitations](#limitations)
- [Privacy](#privacy)
- [License](#license)

---

## Why it exists

Archive tools age badly. The good ones are either closed, paid, tied to a
particular shell, or built on a browser engine and therefore slow to open a
file that weighs a few kilobytes. WinrarX takes the opposite approach: a small
native window, the same keyboard and mouse habits as WinRAR, and an archive
engine that does the work in-process.

The project also serves as a reference for what a modern Win32 application can
still look like in Rust — owner-drawn toolbar with hover states, live column
sorting, a lazily populated folder tree, per-monitor fonts, drag and drop,
per-user file associations with a correct `UserChoice` hash, and a dark theme
that repaints the non-client area instead of ignoring it.

## Screenshots

| Light theme | Dark theme |
| --- | --- |
| ![Light theme](docs/screenshot-light.png?v=2) | ![Dark theme](docs/screenshot-dark.png?v=2) |

| Archive contents | Folder pane hidden |
| --- | --- |
| ![Archive view](docs/screenshot-archive.png?v=2) | ![Folder pane hidden](docs/screenshot-folders.png?v=2) |

The status bar always shows the current totals — folders, files, size and the
compressed size inside an archive — and a link back to the project home.

## Features

### A WinRAR-style shell

- Menu bar with **File**, **Commands**, **Tools**, **Favorites**, **Options**
  and **Help**.
- Owner-drawn toolbar with 48 px icons, captions underneath, hover tracking,
  separators and tooltips. The icons come from a flat colour icon set, embedded
  in the executable and composed into an image list at start-up.
- Address bar with a back-to-parent button and direct path entry: type a folder
  or an archive path and press Enter.
- Folder tree on the left with lazy expansion, drive enumeration, the current
  location selected and kept in sync as you navigate.
- Details list with sortable columns, full-row selection, keyboard navigation
  and drag and drop from Explorer.
- Status bar with selection totals, entry counts and the project link.

### The folder pane that gets out of the way

The tree is visible by default and hides itself after a moment once the pointer
leaves it, giving the list the full width of the window. It comes back when you
touch the left edge, and the **Folders** toolbar button (or
**Options → Show folders pane**) pins or releases it. The divider between the
tree and the list can be dragged to resize the pane; the width is remembered
per user.

### Archive handling

- **ZIP** — list, create, add to an existing archive, extract, test, delete
  entries, read and write comments, AES-256 and legacy ZipCrypto passwords.
- **7z** — list and extract.
- **TAR / TAR.GZ / TGZ** — list and extract.
- **RAR** — list, extract and test through the `UnRAR.exe` that ships with
  WinRAR (WinrarX never redistributes it).

Inside an archive the list becomes a folder browser: double-click a folder
entry to step into it, the title bar follows with `archive - inner/path`, and
the columns switch to **Name / Size / Packed / Ratio / Modified / CRC32 /
Method**.

### Dialogs

Add (archive name, format, compression method, password, delete files after
archiving), Extract (destination with folder picker), password prompt,
progress with a working cancel button, and a folder picker.

### Windows integration

- Opens archives from Explorer, from the command line and through drag and
  drop: `WinrarX.exe photos.zip`.
- Registers `.zip`, `.rar`, `.7z`, `.tar`, `.gz` and `.tgz` per user, plus
  *Open with*, *App Paths* and file-type ProgIds.
- Installer shortcuts, *Apps & features* entry and a clean uninstaller.
- Per-user setup that installs without administrator rights, and a machine-wide
  setup for shared machines.

### Appearance

- Light and dark themes, switchable at runtime from **Options → Dark mode**.
  The dark palette covers the toolbar, address bar, list, header, tree, status
  bar, scroll bars and the title bar, and the choice is stored per user.
- The folder pane, splitter and status link are custom painted, so they follow
  the theme instead of flashing white.

## Supported formats

| Format | Browse | Extract | Create | Add / delete | Test | Notes |
| --- | :---: | :---: | :---: | :---: | :---: | --- |
| ZIP | ✅ | ✅ | ✅ | ✅ | ✅ | AES-256 and ZipCrypto, comments |
| RAR | ✅ | ✅ | — | — | ✅ | needs `UnRAR.exe` from WinRAR |
| 7z | ✅ | ✅ | — | — | — | read-only |
| TAR | ✅ | ✅ | — | — | — | read-only |
| TAR.GZ / TGZ | ✅ | ✅ | — | — | — | read-only |

## Requirements

- Windows 10 or Windows 11 (x64).
- For RAR archives: a WinRAR installation that provides
  `C:\Program Files\WinRAR\UnRAR.exe`. WinrarX detects it automatically.
- No administrator rights for the per-user installer. No runtime, no
  dependencies, no background services.

## Installing

Download the installer from the [latest release](https://github.com/bigmaxx168/WinrarX/releases/latest)
and run it.

[![Per-user installer](https://img.shields.io/badge/Download-per--user%20installer-2ea44f?style=flat-square&logo=windows11&logoColor=white)](https://github.com/bigmaxx168/WinrarX/releases/latest/download/WinrarX-Setup.exe)
[![Machine-wide installer](https://img.shields.io/badge/Download-machine--wide%20installer-1f6feb?style=flat-square&logo=windows11&logoColor=white)](https://github.com/bigmaxx168/WinrarX/releases/latest/download/WinrarX-Setup-machine.exe)
[![Portable build](https://img.shields.io/badge/Download-portable%20zip-555?style=flat-square&logo=windows11&logoColor=white)](https://github.com/bigmaxx168/WinrarX/releases/latest/download/WinrarX-portable.zip)

| Installer | Scope | Administrator |
| --- | --- | --- |
| `WinrarX-Setup.exe` | current user, `%LOCALAPPDATA%\Programs\WinrarX`, `HKCU` | no |
| `WinrarX-Setup-machine.exe` | all users, `%ProgramFiles%\WinrarX`, `HKLM` | yes |
| `WinrarX-portable.zip` | anywhere, single `WinrarX.exe`, no installation | no |

Both install Start menu and desktop shortcuts, an *Apps & features* entry, an
`App Paths` entry so `WinrarX` works from any prompt, and register the archive
types. Uninstall from *Apps & features* or run `Uninstall.exe`.

Silent installation:

```bat
WinrarX-Setup.exe /S
Uninstall.exe /S
```

## Making WinrarX the default

The installer registers all supported types and enables them in *Open with*.
Windows 11 24H2 and later no longer honour the legacy per-user `UserChoice`
hash, so on those builds Windows asks for one confirmation: the last installer
page opens *Settings → Apps → Default apps* filtered to WinrarX, where a single
click makes it the default handler for the six archive types.

Registration can be refreshed at any time without running the installer:

```bat
WinrarX.exe --associate     :: register types and per-user defaults
WinrarX.exe --unassociate   :: remove the registration
```

## Keyboard shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+O` | Open archive |
| `Ctrl+A` | Add files to archive |
| `Ctrl+E` | Extract to a folder |
| `Ctrl+T` | Test archive |
| `Ctrl+D` | Delete files |
| `F3` | View file |
| `F5` | Refresh |
| `Backspace` | Parent folder |
| `Enter` | Open selected item |
| `Delete` | Delete selected files |
| `Alt+F4` | Exit |

## Building from source

The project pins the GNU toolchain because it builds with `windres` and needs no
MSVC installation:

- `rust-toolchain.toml` → `stable-x86_64-pc-windows-gnu`
- `.cargo/config.toml` → default target `x86_64-pc-windows-gnu`

```bat
cargo build             :: debug build
cargo build --release   :: single exe in target\x86_64-pc-windows-gnu\release
cargo test              :: archive engine and association-hash tests
```

`build.rs` runs `windres` to embed `assets/winrarx.ico` and the version
resource, so the executable carries its own icon.

Installers are produced with NSIS:

```powershell
.\build-installer.ps1                  # builds the release exe and both installers into dist\
.\build-installer.ps1 -Version 1.0.1   # bumps the version
```

## Project structure

| Path | Purpose |
| --- | --- |
| `src/main.rs` | Entry point, common controls, accelerator table, message loop, installer hooks |
| `src/app.rs` | Main window: menus, toolbar, tree, list, status bar, navigation, commands, theme |
| `src/archive.rs` | Archive engine: list, create, extract, test, delete, comments, RAR backend |
| `src/assoc.rs` | Per-user file associations and the `UserChoice` hash |
| `src/dialogs.rs` | Add, Extract, Input, Progress and folder-picker dialogs |
| `src/icons.rs` | Toolbar, list and application icons |
| `src/paint.rs` | Supersampled software rasterizer used to draw the icons |
| `src/prefs.rs` | Per-user settings under `HKCU\Software\WinrarX` |
| `src/ui.rs` | Fonts, control helpers, window class registration |
| `src/util.rs` | Wide strings, formatting, shell helpers |
| `assets/` | Icon set, toolbar bitmaps and the resource script |
| `installer/winrarx.nsi` | NSIS setup script (per-user and machine-wide) |
| `build-installer.ps1` | Builds the release binary and both installers |

## Design notes

- **No GUI toolkit.** Every window is a `CreateWindowExW` call; the toolbar,
  status bar and buttons are owner-drawn with GDI. This keeps the binary small
  and the startup time at a few milliseconds.
- **Icons at runtime.** Toolbar images are decoded from embedded 32-bit BMPs
  into an `HIMAGELIST` at start-up; the rest of the icon set is rasterised by a
  small supersampling renderer in `src/paint.rs`.
- **One message pump.** Timers, drag and drop, subclassed header and status bar
  procedures, and the modal dialogs all share the same thread, with modal loops
  where Windows expects them.
- **Per-user settings.** `DarkMode` and `TreeWidth` live in
  `HKCU\Software\WinrarX`, so the per-user installer needs no elevation.
- **Associations done properly.** `src/assoc.rs` computes the `UserChoice` hash
  that Windows 10 and Windows 11 up to 23H2 validate, and detects the newer
  builds where Windows requires a user confirmation instead.

## Limitations

- RAR creation is intentionally left to WinRAR. RAR extraction and testing
  require the `UnRAR.exe` that comes with WinRAR; it is not redistributed here.
- 7z, TAR and TAR.GZ are read-only.
- ZIP is the only writable format, including AES-256 encryption and comments.
- The machine-wide installer needs administrator rights; the per-user installer
  does not.
- Only x64 Windows builds are produced.

## Privacy

WinrarX collects nothing and sends nothing. There is no telemetry, no update
check, no analytics and no network code in the archive path. The only outbound
link in the program is the optional `elzylabs.com` entry in the Help menu and
status bar, opened in your browser only when you click it.

## License

Released under the MIT License. See [LICENSE](LICENSE).

---

Built by [elzylabs.com](https://elzylabs.com).

