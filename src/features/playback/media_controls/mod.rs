//! System media controls: the desktop's now-playing panel, media keys, and headset buttons.
//!
//! This module keeps what the panel shows in step with playback and carries out the commands it
//! sends. Each platform's backend only translates between these types and the system service:
//! MPRIS on Linux, the System Media Transport Controls on Windows, and the Now Playing center on
//! macOS.

use super::{Playback, RepeatMode};
use crate::{
    features::library::{Album, AlbumIndex, Track},
    shared::repaint::Repaint,
};
use std::{
    fs,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, Sender},
        Arc, Mutex, PoisonError,
    },
    thread,
    time::Duration,
};

#[cfg(target_os = "linux")]
#[path = "mpris.rs"]
mod backend;
#[cfg(target_os = "macos")]
#[path = "now_playing.rs"]
mod backend;
#[cfg(windows)]
#[path = "smtc.rs"]
mod backend;

// Rust guideline compliant 2026-10-09

/// How often backends look for playback changes and queued commands.
const POLL_INTERVAL: Duration = Duration::from_millis(20);

/// Whether something is playing, as the panel shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Status {
    Playing,
    Paused,
    Stopped,
}

/// Playback state the panel shows, compared between polls to publish only what changed.
#[derive(Clone, Debug, PartialEq)]
struct Snapshot {
    /// Index of the current track in the library.
    track: Option<usize>,
    status: Status,
    position: Duration,
    /// Volume from 0.0 to 1.0.
    volume: f64,
    shuffle: bool,
    repeat: RepeatMode,
    can_go_next: bool,
    can_go_previous: bool,
    can_play: bool,
    can_pause: bool,
    can_seek: bool,
}

impl Snapshot {
    /// Capture what `playback` is doing with `library`'s tracks.
    fn from_playback(playback: &Playback, library: &Library) -> Self {
        let track = playback
            .current
            .filter(|&index| library.tracks.get(index).is_some());
        let has_track = track.is_some();
        let can_seek = track
            .and_then(|index| library.tracks.get(index))
            .is_some_and(|track| track.duration_ms.is_some());
        Self {
            track,
            status: if playback.is_playing() {
                Status::Playing
            } else if has_track {
                Status::Paused
            } else {
                Status::Stopped
            },
            position: playback.position(),
            volume: f64::from(playback.volume.min(100)) / 100.0,
            shuffle: playback.shuffle_enabled,
            repeat: playback.repeat_mode,
            can_go_next: playback.has_next(),
            can_go_previous: playback.current.is_some() || playback.has_history(),
            can_play: has_track || !library.tracks.is_empty(),
            can_pause: has_track,
            can_seek,
        }
    }
}

/// Requests the panel, media keys, or another app make of the player.
#[derive(Debug)]
enum Command {
    Play,
    Pause,
    #[cfg_attr(
        windows,
        expect(dead_code, reason = "Windows sends play and pause, never a toggle")
    )]
    PlayPause,
    Stop,
    Next,
    Previous,
    /// Move the position by this many microseconds, backward when negative.
    SeekBy(i64),
    /// Jump to `position` if `track` is still playing; `None` means whatever is playing.
    SetPosition {
        track: Option<usize>,
        position: Duration,
    },
    /// Volume from 0.0 to 1.0.
    #[cfg_attr(
        all(not(target_os = "linux"), not(test)),
        expect(dead_code, reason = "only MPRIS lets other apps set the volume")
    )]
    SetVolume(f64),
    SetShuffle(bool),
    SetRepeat(RepeatMode),
}

/// What the panel shows for one track.
struct TrackInfo {
    /// Index of the track in the library, which MPRIS uses as its ID.
    #[cfg_attr(
        not(target_os = "linux"),
        expect(dead_code, reason = "only MPRIS names tracks by ID")
    )]
    index: usize,
    title: String,
    artist: String,
    album_artist: String,
    album: String,
    /// Cover image saved where the system can read it.
    artwork: Option<Arc<Path>>,
    duration: Option<Duration>,
}

/// The library as last published, with album covers saved to files.
#[derive(Default)]
struct Library {
    tracks: Arc<Vec<Track>>,
    track_album: Arc<Vec<Option<AlbumIndex>>>,
    artwork: Vec<Option<Arc<Path>>>,
}

impl Library {
    /// Replace the published library, saving any new album covers.
    fn replace(
        &mut self,
        tracks: Arc<Vec<Track>>,
        track_album: Arc<Vec<Option<AlbumIndex>>>,
        albums: &[Album],
    ) {
        self.tracks = tracks;
        self.track_album = track_album;
        self.artwork = albums
            .iter()
            .map(|album| album.art.as_deref().and_then(save_artwork).map(Arc::from))
            .collect();
    }

    /// What the panel shows for the track at `index`.
    fn track(&self, index: usize) -> Option<TrackInfo> {
        let track = self.tracks.get(index)?;
        let artwork = self
            .track_album
            .get(index)
            .copied()
            .flatten()
            .and_then(|album| self.artwork.get(album.get()))
            .cloned()
            .flatten();
        Some(TrackInfo {
            index,
            title: track.title.clone(),
            artist: track.artist.clone(),
            album_artist: track.album_artist.clone(),
            album: track.album.clone(),
            artwork,
            duration: track.duration_ms.map(Duration::from_millis),
        })
    }
}

/// Save a cover where the system media service can read it, named by its content.
///
/// The folder keeps the name it had when only MPRIS read it, so earlier caches stay in use.
fn save_artwork(bytes: &[u8]) -> Option<std::path::PathBuf> {
    let path = crate::platform::persistence::settings::Settings::file_path()
        .ok()?
        .with_file_name("cached")
        .join("mpris")
        .join(format!(
            "{:x}.{}",
            md5::compute(bytes),
            if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
                "png"
            } else {
                "jpg"
            }
        ));
    if !path.is_file() {
        fs::create_dir_all(path.parent()?).ok()?;
        fs::write(&path, bytes).ok()?;
    }
    Some(path)
}

/// The link between a backend and the player, held by the backend's thread.
struct Session {
    playback: Arc<Mutex<Playback>>,
    library: Arc<Mutex<Library>>,
    shutdown: Arc<AtomicBool>,
    repaint: Repaint,
    sender: Sender<Command>,
    commands: Receiver<Command>,
}

impl Session {
    /// A sender for commands, which the backend hands to the system's callbacks.
    fn sender(&self) -> Sender<Command> {
        self.sender.clone()
    }

    /// Whether the app still wants the controls.
    fn is_running(&self) -> bool {
        !self.shutdown.load(Ordering::Relaxed)
    }

    /// Carry out the queued commands, then wake the app so it shows and saves the changes.
    fn apply_commands(&self) {
        let mut applied = false;
        while let Ok(command) = self.commands.try_recv() {
            let library = self.library.lock().unwrap_or_else(PoisonError::into_inner);
            let mut playback = self.playback.lock().unwrap_or_else(PoisonError::into_inner);
            apply(&mut playback, library.tracks.as_slice(), command);
            applied = true;
        }
        if applied {
            self.repaint.request_repaint();
        }
    }

    /// What playback is doing now.
    fn snapshot(&self) -> Snapshot {
        let library = self.library.lock().unwrap_or_else(PoisonError::into_inner);
        let playback = self.playback.lock().unwrap_or_else(PoisonError::into_inner);
        Snapshot::from_playback(&playback, &library)
    }

    /// What the panel shows for the track at `index`, if there is one.
    fn track(&self, index: Option<usize>) -> Option<TrackInfo> {
        let library = self.library.lock().unwrap_or_else(PoisonError::into_inner);
        library.track(index?)
    }
}

/// Carry out `command` on `playback`, which plays from `tracks`.
fn apply(playback: &mut Playback, tracks: &[Track], command: Command) {
    match command {
        Command::Play => {
            if playback.current.is_some() {
                if playback.is_paused() {
                    playback.toggle_pause();
                }
            } else {
                playback.play_random_track(tracks);
            }
        }
        Command::Pause => {
            if playback.current.is_some() && !playback.is_paused() {
                playback.toggle_pause();
            }
        }
        Command::PlayPause => {
            if playback.current.is_some() {
                playback.toggle_pause();
            } else {
                playback.play_random_track(tracks);
            }
        }
        Command::Stop => playback.stop(),
        Command::Next => playback.skip_next(tracks),
        Command::Previous => playback.previous(tracks),
        Command::SeekBy(offset) => {
            let position = i128::try_from(playback.position().as_micros()).unwrap_or(i128::MAX);
            let target = position.saturating_add(i128::from(offset)).max(0);
            let target = u64::try_from(target).unwrap_or(u64::MAX);
            playback.seek(tracks, Duration::from_micros(target));
        }
        Command::SetPosition { track, position } => {
            if playback.current.is_some()
                && track.is_none_or(|track| playback.current == Some(track))
            {
                playback.seek(tracks, position);
            }
        }
        Command::SetVolume(volume) => {
            // The clamp keeps the rounded value within 0..=100, so the cast cannot truncate.
            playback.set_volume((volume.clamp(0.0, 1.0) * 100.0).round() as u8);
        }
        Command::SetShuffle(shuffle) => {
            if playback.shuffle_enabled != shuffle {
                playback.toggle_shuffle(tracks);
            }
        }
        Command::SetRepeat(repeat) => playback.set_repeat_mode(repeat),
    }
}

/// The system media controls, which stay connected while this value lives.
pub(crate) struct MediaControls {
    library: Arc<Mutex<Library>>,
    shutdown: Arc<AtomicBool>,
}

impl MediaControls {
    /// Start the system media controls on their own thread.
    ///
    /// They act on `playback` and wake the app through `repaint` after each command so it shows
    /// and saves the change. A desktop without the service just goes without the controls.
    pub(crate) fn new(playback: Arc<Mutex<Playback>>, repaint: Repaint) -> Self {
        let library = Arc::new(Mutex::new(Library::default()));
        let shutdown = Arc::new(AtomicBool::new(false));
        let (sender, commands) = mpsc::channel();
        let session = Session {
            playback,
            library: Arc::clone(&library),
            shutdown: Arc::clone(&shutdown),
            repaint,
            sender,
            commands,
        };
        if let Err(error) = thread::Builder::new()
            .name("viper-media-controls".into())
            .spawn(move || backend::run(session))
        {
            eprintln!("Could not start the media controls thread: {error}");
        }
        Self { library, shutdown }
    }

    /// Publish the library the controls play from and show covers of.
    pub(crate) fn set_library(
        &self,
        tracks: Arc<Vec<Track>>,
        track_album: Arc<Vec<Option<AlbumIndex>>>,
        albums: &[Album],
    ) {
        self.library
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .replace(tracks, track_album, albums);
    }
}

impl Drop for MediaControls {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::{apply, Command, Playback};
    use std::time::Duration;

    #[test]
    fn seeking_or_setting_a_position_without_a_track_does_nothing() {
        let mut playback = Playback::default();
        apply(&mut playback, &[], Command::SeekBy(-5_000_000));
        apply(
            &mut playback,
            &[],
            Command::SetPosition {
                track: None,
                position: Duration::from_secs(3),
            },
        );
        assert_eq!(playback.current, None);
    }

    #[test]
    fn volume_requests_are_clamped_to_the_players_range() {
        let mut playback = Playback::default();
        apply(&mut playback, &[], Command::SetVolume(1.7));
        assert_eq!(playback.volume, 100);
        apply(&mut playback, &[], Command::SetVolume(0.255));
        assert_eq!(playback.volume, 26);
    }
}
