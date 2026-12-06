# Changelog

All notable changes to Viper Music are documented here, for the people who use it.
Each release adds its notes at the top; see docs/release.md.

## [26.12.0] - 2026-12-06

### Added

- Viper Music now runs on macOS and Windows, with the same library, playback, Samba shares, CD ripping, tray menu, media keys, and automatic updates as on Linux. Download the disk image for macOS or the installer for Windows from the release page.

## [26.11.13] - 2026-11-29

### Changed

- Buttons, sliders, the tabs and choices in Preferences, album rating stars, progress bars, and error messages have a refreshed, consistent look. Error messages now close on their own after about five seconds instead of ten.
- Buttons, sliders, checkboxes, tabs, and rating stars show a pointing-hand cursor when the pointer is over them, like albums and songs already did.

### Fixed

- The lyrics scrollbar no longer flashes each time the lyrics move to the next line.
- Right-clicking a button no longer leaves it highlighted as if selected.

## [26.11.12] - 2026-11-13

### Fixed

- Discord no longer shows a song as playing for hours after you pause it. A paused song now comes off your profile after 5 minutes and returns when you resume.

## [26.11.11] - 2026-11-09

### Changed

- The version chip at the right end of the menu bar shows the version number without a leading "v".

## [26.11.10] - 2026-11-06

### Fixed

- Volume changes from media keys or the desktop's player controls now show on the volume slider and are kept after a restart.
- The window keeps its size after logging out while Viper Music is in the system tray.
- Restarting to install an update while a CD is being read or ripped now waits until the disc is done, instead of stopping the rip.
- Pressing Connect to Last.fm again while signing in no longer makes the sign-in fail.
- Pausing right as the next song starts with gapless playback on now shows that song instead of the one that just ended.
- Deleting the file of a song that just started with gapless playback now stops it, like deleting any playing song, instead of showing another song's details.
- Quitting while a CD is being ripped now asks whether to wait for the disc to finish or stop ripping, instead of cutting the rip short.
- A song that can't be opened is now skipped the same way with gapless playback on or off, instead of stopping playback and clearing the queue when gapless is off. If several in a row can't be opened, playback stops and the rest of the queue is kept.
- Check for updates in Preferences now always shows its progress and result, even when a check was already running, and a check that fails while offline no longer hides an update that was already found.

## [26.11.9] - 2026-11-06

### Fixed

- Closing the window from the taskbar now hides Viper Music to the tray with the music still playing, and launching it again brings the window back. Before, closing it this way stopped the music, and the window would not open again until Viper Music was quit from the tray.
- Viper Music now finishes loading your music on desktops without a system tray, where it used to stay on the loading screen and could not play anything.
- Launching Viper Music twice in quick succession, such as with a double click, now brings up one window instead of two, one of which stopped updating.
- If Viper Music can't read its saved settings when it starts, it no longer saves the defaults over them, which used to erase your music folder, ratings, favorites, and play counts. It now says that changes won't be saved until it can read them again.
- Untagged songs added to your music folder while Viper Music is open now show their file and folder names as the title and album, as they do after a full rescan, instead of appearing blank.
- Viper Music keeps watching your music folder for added and removed songs after a problem watching it, instead of no longer noticing changes until it restarts.
- Removing a song from your music folder no longer counts another play for the album that is playing, or scrobbles the playing song to Last.fm a second time.
- Playing an album with shuffle on now includes its first song, which it used to skip, and can start on any of its songs.
- With gapless playback on, turning repeat off during an album's last song now stops at the end instead of starting the album again. With repeat on, there is now a brief pause where the album starts over.
- Letting go of the seek bar after the song changed during the drag no longer jumps the next song to that point.
- The Rip page no longer stays on "Reading the disc" when no music is playing, and a click just as a rip finishes no longer loses its summary or leaves the rip running.

## [26.11.8] - 2026-11-06

### Fixed

- The File, Library, Playback, View and Help menus sit right next to the logo at the top left again, instead of starting past the sidebar.

## [26.11.7] - 2026-11-05

### Changed

- Viper Music's window has been rebuilt so the album grid and song lists scroll smoothly, album covers load faster, and the seek bar glides along while a song plays. Columns in the song list, the album list and an album's track list line up again, and the audio info chip next to the volume is more compact.

## [26.11.5] - 2026-11-05

### Fixed

- Songs you play while the window is minimized are now scrobbled to Last.fm and show as now playing there.

## [26.11.4] - 2026-11-05

### Fixed

- Discord now keeps up with the song you're playing while the window is minimized, instead of staying stuck on the song that was playing when you minimized it.

## [26.11.3] - 2026-11-04

### Added

- You can now edit an album's tags from its right-click menu, by hand or by looking the album up on MusicBrainz and picking the matching release.
- You can hide pages from the sidebar by right-clicking them, or choose which pages it shows in Preferences → View; hidden pages stay in the View menu. The sidebar's right-click menu now matches the album right-click menu.
- Album covers in the album grid and tracks in an album's track list now light up when you hover over them.

### Changed

- Discord Rich Presence works without setting up your own Discord application, and Preferences → Services lets you choose what it shows: the song, artist, album, time left, and whether it stays up while paused.

## [26.11.2] - 2026-11-04

### Fixed

- Choosing Quit from the system tray menu now quits Viper Music even while its window is minimized.

## [26.11.1] - 2026-11-04

### Added

- Rip CD now finds and rips from CD drives on Windows and macOS, not only Linux, without needing cdparanoia.

## [26.11.0] - 2026-11-03

### Added

- A new Rip CD page in the sidebar copies an audio CD into your library as FLAC files, named and tagged with the album, tracks and cover from MusicBrainz, which you can edit before ripping. A bar under Rip CD in the sidebar shows how far a rip has got while you use the rest of Viper Music.

### Fixed

- With gapless playback on, turning on shuffle or repeat or adding songs to the queue while nothing is playing no longer starts playback on its own, and a song that can't be opened stops playback instead of being tried again and again.
- Clicking Disconnect for Last.fm in Preferences → Connections while sign-in is still finishing no longer signs you back in a moment later.
- Quitting from the tray or the File menu no longer sometimes reopens the window instead, which made Viper Music quit the next time you only closed the window to the tray.

## [26.0.1] - 2026-10-31

### Changed

- Change version numbers to CalVer YY.N.P
- Change the seek bar to redraw only when it moves, using less CPU

### Fixed

- Fix playback stopping after a song while the window is minimized

## [0.6.3] - 2026-10-25

### Changed

- Change the version chip to a rounded rectangle

## [0.6.2] - 2026-10-25

### Changed

- Change the update card to ease in more slowly

### Fixed

- Fix Preferences saying up to date before the first update check

## [0.6.1] - 2026-10-25

### Changed

- Change the About page to drop the links and the data notes

## [0.6.0] - 2026-10-25

### Added

- Add automatic updates from GitHub releases

### Changed

- Change the local install to the self-updating AppImage

## [0.5.9] - 2026-10-24

### Fixed

- Fix the taskbar and title bar icon not following the chosen logo

## [0.5.8] - 2026-10-24

### Added

- Add a choice of cassette logo color ways

### Fixed

- Fix stale icon sizes lingering after install

## [0.5.7] - 2026-10-24

### Changed

- Change the app logo to the green and pink cassette

### Fixed

- Fix the first launch after login doing nothing when Viper Music was hidden to the tray

## [0.5.6] - 2026-10-24

### Changed

- Change the app logo to the new cassette design

## [0.5.5] - 2026-10-24

### Added

- Add a version chip to the menu bar

## [0.5.4] - 2026-10-24

### Changed

- Change releases to set the version from the release script

### Fixed

- Fix reopening Viper from the app menu while it runs in the tray

## [0.5.3] - 2026-10-24

### Changed

- Change the app logo to the simplified petal icon

## [0.5.2] - 2026-10-24

### Added

- Add CLAUDE.md with the release procedure

### Changed

- Change the CLAUDE.md PATH note for the Bash tool
- Change the app logo to the new design

## [0.5.1] - 2026-10-21

### Added

- Add Play and Pause tray items and open the tray menu on left click

## [0.5.0] - 2026-10-21

### Added

- Add git-cliff changelog config and generated CHANGELOG.md
- Add build and release scripts

### Changed

- Rename release title to Viper Music

### Fixed

- Fix release notes output in AppImage workflow

### Other

- Generate release notes with git-cliff
- Document how to cut a release with git-cliff
- Set release version from the tag
- Close to the system tray and upgrade eframe to 0.36

## [0.1.0] - 2026-10-20

### Added

- Add album sorting controls
- Add Discord Rich Presence and rebrand as Viper
- Add paginated album list view
- Add Samba share support and refine connection settings
- Add AppImage packaging workflow
- Add Arch install and uninstall scripts
- Add compact sidebar and Catppuccin themes with shared styling
- Add Rosé Pine themes
- Add automatic lyrics panel
- Add playback modes and queue management
- Add keyboard shortcuts and queue access
- Add Rust PipeWire MIDI mixer
- Add random track control and space player buttons evenly
- Add resizable album list columns and shuffle shortcut
- Add album context menus to grid and list
- Add album queue action to context menu
- Add Last.fm scrobbling and fix repeat navigation
- Add Linux MPRIS support
- Add Songs view, notifications, keyboard navigation, and accessibility
- Add resizable song list columns and fix divider text padding
- Add GitHub workflow that builds the Linux AppImage on version tags

### Changed

- Update README and current app UI
- Improve album views and settings UI
- Polish album favorite and rating controls
- Polish preferences and playback audio details
- Refactor source into domain modules
- Use Inter as the default UI font
- Use Phosphor icons across the UI
- Refactor album views and replace FFmpeg with Symphonia
- Move album card into album grid view
- Improve scan notices and read WMA metadata
- Polish menu bar dropdowns
- Refactor app into workbench and feature modules
- Refactor feature modules and document public APIs
- Make event handling matches exhaustive
- Use typed optional album references
- Improve lyrics panel layout and resizing
- Refactor artwork handling and use logo asset
- Update application logo
- Rename Viper app to Viper Music
- Use mixer logo for Viper Music
- Update Viper Music logo
- Update Viper icon and transport bar, remove bundled mixer
- Rename Arch package manager script
- Move music config to viper-music
- Make album format badges optional
- Use static placeholders for missing album art
- Improve gapless track preparation
- Use Rodio queue for gapless playback
- Improve playback queue popup layout
- Use Rodio track position and pause state
- Update app icon to native 512px asset
- Use CD icon for Albums navigation
- Refactor for performance and module structure

### Fixed

- Fix sidebar resize behavior
- Fix icon spacing to be equal
- Fix album highlight deselection
- Stop focus shortcut from typing the F key into the search field

### Other

- First commit
- Ui update
- Refine navigation and selection highlights
- Cache album artwork and refine playback controls
- Organize modules by responsibility
- Consolidation of album view
- Update
- Clarify application startup and library scanning modules
- Emphasize album art browsing in README
- Clarify saved Samba connection details
- Speed up SMB library scanning
- Warn while keeping tracks without metadata
- Skip and report empty audio files
- Continue scans after track tag errors
- Set album pagination to 30 items
- Register Viper as an audio player
- Speed up SMB scans with metadata caching and buffered reads
- Keep sidebar resizable in compact mode
- Apply project rules to API docs and secret storage
- Store SMB passwords in SQLite again
- Refine albums toolbar layout
- Style Home action buttons
- Adjust album toolbar and grid spacing
- Widen player bar track info area
- Document Viper purpose and credential storage
- Add date to album track panel
- Persist lyrics panel visibility
- Smooth lyrics auto-follow scrolling
- Bound gapless playback preloading
- Load album artwork asynchronously
- Smooth album artwork loading
- Smooth album artwork loading transition
- Style lyrics resize separator
- Preserve album artwork when closing details
- Even album toolbar button spacing
- Enforce single music player instance
- Revert to a31b039 - remove incoming queue move changes
- Refine playback transport controls
- Swap queue and random transport buttons
- Updated icon
- Cool ass jacket labels
- Avoid playback pause when enqueueing
- Parallelize SMB metadata scanning
- Prioritize queued tracks during album playback
- Preserve active track when queueing during gapless playback
- Insert queued tracks before album continuation
- Preempt gapless album track on queue insertion
- Avoid restarting playback when queueing during gapless
- Match album menu to file dropdown styling
- Clear album selection on blank space click
- Keep album track sidebar visible without selection
- Restore double-click album playback
- Keep Discord settings in Services preferences
- Store Discord application ID in credential store
- Avoid playback restart on queue edits
- Keep album and shared UI changes on main
- Store SMB passwords in OS credential store
- Keep lossless and lossy copies of an album as separate albums
- Keep album header controls inside the side panel

### Removed

- Remove audio device requirement from README
- Remove hyphens from README description
