<a href="https://github.com/PolarisPyra/ViperMusic/releases/latest"><img align="right" src="https://img.shields.io/github/v/release/PolarisPyra/ViperMusic?label=version" alt="Latest version"></a>

# Viper

## Why Viper exists

Viper is a fast, album-centric native music player for Linux, macOS, and Windows with a low memory footprint. It is designed to browse and play music from local folders or Samba shares, including libraries served by Navidrome.

## Security

Saved passwords, API keys, shared secrets, and session tokens are stored in the operating system's credential store, not in SQLite. Credentials from older SQLite settings are migrated to the credential store and cleared from the database when loaded. Application preferences, account names, and library state remain in SQLite in Viper's settings folder (see [Settings folder](#settings-folder)).

## Requirements

- Rust and Cargo
- Linux: the packages in `.github/actions/setup/action.yml` (ALSA, D-Bus, fontconfig, FreeType,
  `libsmbclient`, and xkbcommon headers)
- macOS 11 or later, with the Xcode command line tools
- Windows 10 or later, with the MSVC build tools

## Run

```sh
cargo run --release
```

Discord Rich Presence needs the app's Discord application ID at build time. Put it in a `.env` file at the repository root, which git ignores, or set it in the environment:

```sh
DISCORD_APPLICATION_ID=<application id>
```

Release builds get it from the `DISCORD_APPLICATION_ID` repository secret. Builds without it work, but leave Rich Presence out.

The app opens to the Home view. To select or change the music folder, choose **Library → Choose Music Folder**. The selected folder is saved and scanned automatically on later launches. Scan progress appears beside the current page title.

## Features

- Browse the Home, Albums, and Songs views. Search matches album titles and artists, and the Songs view also matches track titles, so tracks without album tags stay reachable.
- Double-click an album or song to play it; single-click selects. Right-click for **Play next**, **Add to queue**, **Go to album**, and **Open containing folder**.
- Click the now-playing artwork or title to jump to its album. Drag on the seek bar to preview a position; playback seeks when you release.
- Edit **Up Next** in a side panel (`Q`) that stays open while you browse; drag songs to reorder them.
- Home shelves show up to 20 albums; **See all** opens the album browser with the matching sort.
- Keyboard: arrows move the selection, `Enter` opens or plays it, `Space` plays or pauses, `Ctrl ←/→` seeks, `Ctrl ↑/↓` changes volume, and `Ctrl +/−/0` zooms (`⌘` instead of `Ctrl` on macOS). See **Help → Keyboard Shortcuts** for the full list.
- Media keys, headset buttons, and the system's media controls work on every platform: MPRIS on Linux, the Now Playing widget and Control Center on macOS, and the media overlay on Windows.
- Closing the window keeps music playing in the system tray (the menu bar on macOS, the notification area on Windows).
- Navigate with the File, Library, Playback, View, and Help menus, and choose a startup page from a sidebar item's context menu.
- Errors appear as dismissible notifications in the bottom-right corner.
- Album metadata falls back to filenames and folders when tags are missing. Albums are grouped by album artist when available, while track artists remain visible.
- Disc folders such as `CD1`, `Disc 2`, and `Disk 3` use the parent folder as the album name and artwork location.
- Load cover art from neighboring image files or embedded audio artwork; artwork is reduced to a 320 px thumbnail and cached.
- Read audio metadata and embedded artwork with Lofty and Symphonia.

Preferences let you choose your music folder and startup page.

## Settings folder

Preferences and album state are stored in SQLite as `viper-music/viper.sqlite3` in:

| Platform | Folder |
| --- | --- |
| Linux | `~/.config` |
| macOS | `~/Library/Application Support` |
| Windows | `%APPDATA%` |

On Linux, Viper moves the existing `~/.config/viper/` directory on first launch when the new location is absent. Databases from the older `~/.config/musicplayer/` location are copied when needed.

## Build an AppImage

Build a distributable AppImage for x86_64 Linux:

```sh
scripts/build.sh appimage
```

The output is `target/appimage/Viper-Music-x86_64.AppImage`, under the same name for every
version. The first run downloads linuxdeploy into `~/.cache/viper/appimage-tools/`; subsequent
runs reuse it. Build on the oldest Linux distribution you intend to support for the best
compatibility with older systems.

## Build for macOS

On a Mac, build a universal (Apple silicon and Intel) app:

```sh
scripts/build.sh macos
```

The output is `target/macos/Viper-Music-macOS.dmg` for installing and `Viper-Music-macOS.zip`, which
installed copies update from. The app is signed ad hoc, not notarized, so the first time you open a
downloaded copy, right-click it and choose **Open**. Once it is in a folder you can write to, such
as Applications, Viper Music updates itself from GitHub releases.

## Build for Windows

From Git Bash on Windows, build the app:

```sh
scripts/build.sh windows
```

The output is `target/windows/Viper-Music-x86_64.exe`, a standalone program, and, when
[Inno Setup](https://jrsoftware.org/isinfo.php) 6 is installed, `Viper-Music-Setup-x86_64.exe`,
which installs Viper Music for the current user with a Start menu shortcut. Both update themselves
from GitHub releases.

## Install locally

From a checkout of this repository, install Viper for your user with:

```sh
scripts/build.sh install
```

The command builds the AppImage and installs it under `~/.local` (`bin/viper`, the hicolor icon,
and `share/applications/viper.desktop`). Installed this way, or run as a downloaded release
AppImage, Viper Music checks GitHub for a new release every hour, installs it in place, and offers
a restart. Set `PREFIX` to install somewhere else. Cargo and
the native build/runtime dependencies must already be installed. The script reports whether the
launcher is new, up to date, or stale and rewritten, and refreshes the desktop, icon, and KDE
caches so the menu picks it up. Settings and music files are not touched.

## Samba / SMB libraries

Open **Preferences → Connections → Samba / SMB share** and enter a share URL such as
`smb://nas.local/Music/Albums`. Username, password, and workgroup are optional for guest
shares; share settings are saved in Viper's local SQLite database, while the password is stored in the
operating system's credential store. On macOS and Windows, Viper connects the share with the
system's own SMB client. On Linux, Viper uses Pavão and the
system `libsmbclient` library. Install `libsmbclient-dev` to build and `libsmbclient` to run
the application (for Debian or Ubuntu, `sudo apt install libsmbclient-dev libsmbclient`).
SMB1-only servers require insecure legacy protocol support and are not enabled by default.

## Releases

Releases follow [docs/release.md](docs/release.md). In short:

- Versions are CalVer, `YY.M.N`: the two-digit year, the month, and which release of that month it
  is, from 0 (`26.11.4` → `26.11.5`, then `26.12.0` in a new month). `scripts/release.sh next`
  prints the next one; never set a version by hand.
- Every commit that changes the app ends its message with a `Changelog:` paragraph for users, such
  as `Changelog: Fixed: …`, or `Changelog: none`. The rules are in
  [docs/changelog-style.md](docs/changelog-style.md). Turn on the hook that checks it once per
  clone with `git config core.hooksPath scripts/hooks`.
- After each push to `main` that passes CI, the Release workflow keeps a **Release vYY.M.N** pull
  request up to date with the next version and its notes. Merging it with a merge commit
  (`gh pr merge release --merge`) tags the release, builds the Linux, macOS, and Windows packages,
  and creates the GitHub release with the notes from `CHANGELOG.md`.
- To release right away from a clean, up-to-date `main`, run `scripts/release.sh bump`.

## Project layout

- `src/app/` creates the window (`bootstrap.rs`), owns application state (`application.rs`), runs each frame (`runtime.rs`), and handles keyboard shortcuts, scanning, and folder watching.
- `src/workbench/` lays out the shell: menu bar, sidebar, player bar, queue panel, and the active page.
- `src/features/` holds the Home, Albums, Songs, lyrics, and preferences views, plus the library model and scanner (`library/`) and Rodio playback with the system's media controls (`playback/`).
- `src/platform/` stores settings in SQLite and credentials in the OS keyring (`persistence/`), talks to Discord and Last.fm (`presence/`), and holds what differs by platform: the tray, the app icon, single-instance handoff, and self-updating packages.
- `src/shared/` provides themes, reusable controls, notifications, and artwork loading and caching.
