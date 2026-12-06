//! Media controls backend for the macOS Now Playing center and remote commands.
//!
//! Commands arrive on the main thread, which GPUI keeps running, and are queued for this module's
//! thread like every other backend's. Publishing to the Now Playing center works from any thread.

use super::{Command, Session, Snapshot, Status, TrackInfo, POLL_INTERVAL};
use crate::features::playback::RepeatMode;
use block2::RcBlock;
use objc2::{rc::Retained, runtime::AnyObject, AnyThread};
use objc2_app_kit::NSImage;
use objc2_foundation::{NSArray, NSMutableDictionary, NSNumber, NSSize, NSString};
use objc2_media_player::{
    MPChangePlaybackPositionCommandEvent, MPChangeRepeatModeCommandEvent,
    MPChangeShuffleModeCommandEvent, MPMediaItemArtwork, MPMediaItemPropertyAlbumArtist,
    MPMediaItemPropertyAlbumTitle, MPMediaItemPropertyArtist, MPMediaItemPropertyArtwork,
    MPMediaItemPropertyPlaybackDuration, MPMediaItemPropertyTitle, MPNowPlayingInfoCenter,
    MPNowPlayingInfoPropertyElapsedPlaybackTime, MPNowPlayingInfoPropertyPlaybackRate,
    MPNowPlayingPlaybackState, MPRemoteCommand, MPRemoteCommandCenter, MPRemoteCommandEvent,
    MPRemoteCommandHandlerStatus, MPRepeatType, MPShuffleType, MPSkipIntervalCommandEvent,
};
use std::{
    ptr::NonNull,
    sync::mpsc::Sender,
    thread,
    time::{Duration, Instant},
};

// Rust guideline compliant 2026-10-09

/// How far the reported position may drift from the extrapolated one before it is resent.
const DRIFT: Duration = Duration::from_secs(2);

/// Seconds the skip buttons move, matching the ten seconds Apple's own players use.
const SKIP_SECONDS: f64 = 10.0;

/// Serve the Now Playing center until the app drops its media controls.
pub(super) fn run(session: Session) {
    let remote = Remote::connect(&session);
    // SAFETY: `defaultCenter` has no preconditions and returns the process-wide center.
    let center = unsafe { MPNowPlayingInfoCenter::defaultCenter() };
    let mut previous: Option<Snapshot> = None;
    let mut shown = Shown::default();
    while session.is_running() {
        session.apply_commands();
        let snapshot = session.snapshot();
        remote.update(&snapshot, previous.as_ref());
        if shown.track != snapshot.track {
            shown.track = snapshot.track;
            shown.info = session.track(snapshot.track).map(|track| Info::new(&track));
            shown.sent = None;
        }
        if shown.is_stale(&snapshot) {
            shown.publish(&center, &snapshot);
        }
        previous = Some(snapshot);
        thread::sleep(POLL_INTERVAL);
    }
    shown.info = None;
    shown.publish(&center, &Snapshot::stopped());
    remote.disconnect();
}

impl Snapshot {
    /// What the center shows once the app no longer plays.
    fn stopped() -> Self {
        Self {
            track: None,
            status: Status::Stopped,
            position: Duration::ZERO,
            volume: 0.0,
            shuffle: false,
            repeat: RepeatMode::Off,
            can_go_next: false,
            can_go_previous: false,
            can_play: false,
            can_pause: false,
            can_seek: false,
        }
    }
}

/// The remote commands Viper handles, with the targets that unregister its handlers.
struct Remote {
    center: Retained<MPRemoteCommandCenter>,
    targets: Vec<(Retained<MPRemoteCommand>, Retained<AnyObject>)>,
}

impl Remote {
    /// Register a handler for each remote command that queues it for `session`.
    fn connect(session: &Session) -> Self {
        // SAFETY: `sharedCommandCenter` has no preconditions and returns the process-wide center.
        let center = unsafe { MPRemoteCommandCenter::sharedCommandCenter() };
        let mut remote = Self {
            center,
            targets: Vec::new(),
        };
        let center = &remote.center;
        // SAFETY: each getter only returns one of the center's commands; the skip commands are
        // given intervals before any handler is registered.
        let commands: [(
            Retained<MPRemoteCommand>,
            fn(&MPRemoteCommandEvent) -> Option<Command>,
        ); 10] = unsafe {
            let forward = center.skipForwardCommand();
            let backward = center.skipBackwardCommand();
            let intervals =
                NSArray::from_retained_slice(&[NSNumber::numberWithDouble(SKIP_SECONDS)]);
            forward.setPreferredIntervals(&intervals);
            backward.setPreferredIntervals(&intervals);
            [
                (center.playCommand(), |_| Some(Command::Play)),
                (center.pauseCommand(), |_| Some(Command::Pause)),
                (center.togglePlayPauseCommand(), |_| {
                    Some(Command::PlayPause)
                }),
                (center.stopCommand(), |_| Some(Command::Stop)),
                (center.nextTrackCommand(), |_| Some(Command::Next)),
                (center.previousTrackCommand(), |_| Some(Command::Previous)),
                (Retained::into_super(forward), |event| skip(event, 1.0)),
                (Retained::into_super(backward), |event| skip(event, -1.0)),
                (
                    Retained::into_super(center.changePlaybackPositionCommand()),
                    set_position,
                ),
                (
                    Retained::into_super(center.changeShuffleModeCommand()),
                    set_shuffle,
                ),
            ]
        };
        // SAFETY: as above, the getter only returns one of the center's commands.
        let repeat = unsafe { Retained::into_super(center.changeRepeatModeCommand()) };
        for (command, parse) in commands.into_iter().chain([(
            repeat,
            set_repeat as fn(&MPRemoteCommandEvent) -> Option<Command>,
        )]) {
            let target = add_handler(&command, session.sender(), session.repaint.clone(), parse);
            remote.targets.push((command, target));
        }
        remote
    }

    /// Enable the commands that make sense now and show the shuffle and repeat modes.
    fn update(&self, snapshot: &Snapshot, previous: Option<&Snapshot>) {
        let changed = |field: fn(&Snapshot) -> bool| {
            previous.is_none_or(|previous| field(previous) != field(snapshot))
        };
        let center = &self.center;
        // SAFETY: the getters only return the center's commands, and enabling or disabling a
        // command or setting its displayed mode has no further preconditions.
        unsafe {
            if changed(|snapshot| snapshot.can_play) {
                center.playCommand().setEnabled(snapshot.can_play);
                center
                    .togglePlayPauseCommand()
                    .setEnabled(snapshot.can_play);
            }
            if changed(|snapshot| snapshot.can_pause) {
                center.pauseCommand().setEnabled(snapshot.can_pause);
                center.stopCommand().setEnabled(snapshot.can_pause);
            }
            if changed(|snapshot| snapshot.can_go_next) {
                center.nextTrackCommand().setEnabled(snapshot.can_go_next);
            }
            if changed(|snapshot| snapshot.can_go_previous) {
                center
                    .previousTrackCommand()
                    .setEnabled(snapshot.can_go_previous);
            }
            if changed(|snapshot| snapshot.can_seek) {
                center.skipForwardCommand().setEnabled(snapshot.can_seek);
                center.skipBackwardCommand().setEnabled(snapshot.can_seek);
                center
                    .changePlaybackPositionCommand()
                    .setEnabled(snapshot.can_seek);
            }
            if changed(|snapshot| snapshot.shuffle) {
                center
                    .changeShuffleModeCommand()
                    .setCurrentShuffleType(if snapshot.shuffle {
                        MPShuffleType::Items
                    } else {
                        MPShuffleType::Off
                    });
            }
            if previous.is_none_or(|previous| previous.repeat != snapshot.repeat) {
                center
                    .changeRepeatModeCommand()
                    .setCurrentRepeatType(match snapshot.repeat {
                        RepeatMode::Off => MPRepeatType::Off,
                        RepeatMode::One => MPRepeatType::One,
                        RepeatMode::All => MPRepeatType::All,
                    });
            }
        }
    }

    /// Unregister every handler, so the system stops offering Viper's controls.
    fn disconnect(self) {
        for (command, target) in &self.targets {
            // SAFETY: `target` is the object `addTargetWithHandler` returned for this command.
            unsafe { command.removeTarget(Some(target)) };
        }
    }
}

/// Queue the command `parse` reads from each `command` event, then wake the app.
fn add_handler(
    command: &MPRemoteCommand,
    sender: Sender<Command>,
    repaint: crate::shared::repaint::Repaint,
    parse: fn(&MPRemoteCommandEvent) -> Option<Command>,
) -> Retained<AnyObject> {
    let handler = RcBlock::new(move |event: NonNull<MPRemoteCommandEvent>| {
        // SAFETY: the system passes a valid event that lives for the duration of the call.
        let event = unsafe { event.as_ref() };
        match parse(event).map(|command| sender.send(command)) {
            Some(Ok(())) => {
                repaint.request_repaint();
                MPRemoteCommandHandlerStatus::Success
            }
            Some(Err(_)) | None => MPRemoteCommandHandlerStatus::CommandFailed,
        }
    });
    // SAFETY: the block matches the handler signature and is copied by the command, which keeps
    // it until `removeTarget` is called with the returned target.
    unsafe { command.addTargetWithHandler(&handler) }
}

/// A skip by the event's interval, forward when `direction` is positive.
fn skip(event: &MPRemoteCommandEvent, direction: f64) -> Option<Command> {
    let event = event.downcast_ref::<MPSkipIntervalCommandEvent>()?;
    // SAFETY: reading the interval of a skip event has no preconditions.
    let seconds = unsafe { event.interval() };
    let seconds = if seconds > 0.0 { seconds } else { SKIP_SECONDS };
    // Clamped well inside i64 microseconds, so the cast cannot overflow.
    Some(Command::SeekBy(
        (direction * seconds * 1_000_000.0).clamp(-1e15, 1e15) as i64,
    ))
}

/// A jump to the position the user dragged the scrubber to.
fn set_position(event: &MPRemoteCommandEvent) -> Option<Command> {
    let event = event.downcast_ref::<MPChangePlaybackPositionCommandEvent>()?;
    // SAFETY: reading the position of a position event has no preconditions.
    let seconds = unsafe { event.positionTime() };
    Some(Command::SetPosition {
        track: None,
        position: Duration::try_from_secs_f64(seconds.max(0.0)).ok()?,
    })
}

/// Shuffle on or off, as the event asks.
fn set_shuffle(event: &MPRemoteCommandEvent) -> Option<Command> {
    let event = event.downcast_ref::<MPChangeShuffleModeCommandEvent>()?;
    // SAFETY: reading the shuffle type of a shuffle event has no preconditions.
    let shuffle = unsafe { event.shuffleType() };
    Some(Command::SetShuffle(shuffle != MPShuffleType::Off))
}

/// The repeat mode the event asks for.
fn set_repeat(event: &MPRemoteCommandEvent) -> Option<Command> {
    let event = event.downcast_ref::<MPChangeRepeatModeCommandEvent>()?;
    // SAFETY: reading the repeat type of a repeat event has no preconditions.
    let repeat = unsafe { event.repeatType() };
    Some(Command::SetRepeat(match repeat {
        MPRepeatType::One => RepeatMode::One,
        MPRepeatType::All => RepeatMode::All,
        _ => RepeatMode::Off,
    }))
}

/// The parts of the Now Playing info that only change with the track.
struct Info {
    title: Retained<NSString>,
    artist: Retained<NSString>,
    album: Retained<NSString>,
    album_artist: Retained<NSString>,
    duration: Option<Retained<NSNumber>>,
    artwork: Option<Retained<MPMediaItemArtwork>>,
}

impl Info {
    /// Convert `track` to the objects the center takes, loading its cover once.
    fn new(track: &TrackInfo) -> Self {
        Self {
            title: NSString::from_str(&track.title),
            artist: NSString::from_str(&track.artist),
            album: NSString::from_str(&track.album),
            album_artist: NSString::from_str(&track.album_artist),
            duration: track
                .duration
                .map(|duration| NSNumber::numberWithDouble(duration.as_secs_f64())),
            artwork: track.artwork.as_deref().and_then(artwork),
        }
    }
}

/// Load the cover at `path` as Now Playing artwork.
fn artwork(path: &std::path::Path) -> Option<Retained<MPMediaItemArtwork>> {
    let path = NSString::from_str(path.to_str()?);
    let image = NSImage::initWithContentsOfFile(NSImage::alloc(), &path)?;
    let size: NSSize = image.size();
    // The center asks for the cover at various sizes; the full image scales to any of them.
    let request = RcBlock::new(move |_: NSSize| NonNull::from(&*image));
    // SAFETY: the block matches the request handler signature and keeps `image` alive for as
    // long as the artwork can call it, so the returned pointer stays valid.
    Some(unsafe {
        MPMediaItemArtwork::initWithBoundsSize_requestHandler(
            MPMediaItemArtwork::alloc(),
            size,
            &request,
        )
    })
}

/// What the center was last told, to resend only when it would show something wrong.
#[derive(Default)]
struct Shown {
    track: Option<usize>,
    info: Option<Info>,
    /// Status and position last sent, and when.
    sent: Option<(Status, Duration, Instant)>,
}

impl Shown {
    /// Whether the center shows another status or a position that has drifted from playback.
    fn is_stale(&self, snapshot: &Snapshot) -> bool {
        let Some((status, position, at)) = self.sent else {
            return true;
        };
        if status != snapshot.status {
            return true;
        }
        let expected = if status == Status::Playing {
            position + at.elapsed()
        } else {
            position
        };
        expected.abs_diff(snapshot.position) > DRIFT
    }

    /// Send the track, status, and position to `center`.
    fn publish(&mut self, center: &MPNowPlayingInfoCenter, snapshot: &Snapshot) {
        let info = self.info.as_ref().map(|info| {
            let dictionary = NSMutableDictionary::<NSString, AnyObject>::new();
            let rate = if snapshot.status == Status::Playing {
                1.0
            } else {
                0.0
            };
            let elapsed = NSNumber::numberWithDouble(snapshot.position.as_secs_f64());
            let rate = NSNumber::numberWithDouble(rate);
            // SAFETY: the keys are constant strings exported by the MediaPlayer framework.
            unsafe {
                dictionary.insert(MPMediaItemPropertyTitle, &*info.title);
                dictionary.insert(MPMediaItemPropertyArtist, &*info.artist);
                dictionary.insert(MPMediaItemPropertyAlbumTitle, &*info.album);
                dictionary.insert(MPMediaItemPropertyAlbumArtist, &*info.album_artist);
                if let Some(duration) = &info.duration {
                    dictionary.insert(MPMediaItemPropertyPlaybackDuration, &**duration);
                }
                if let Some(artwork) = &info.artwork {
                    dictionary.insert(MPMediaItemPropertyArtwork, &**artwork);
                }
                dictionary.insert(MPNowPlayingInfoPropertyElapsedPlaybackTime, &*elapsed);
                dictionary.insert(MPNowPlayingInfoPropertyPlaybackRate, &*rate);
            }
            dictionary
        });
        let state = match snapshot.status {
            Status::Playing => MPNowPlayingPlaybackState::Playing,
            Status::Paused => MPNowPlayingPlaybackState::Paused,
            Status::Stopped => MPNowPlayingPlaybackState::Stopped,
        };
        // SAFETY: the dictionary holds only the documented keys with values of their types.
        unsafe {
            center.setNowPlayingInfo(info.as_deref().map(|info| &**info));
            center.setPlaybackState(state);
        }
        self.sent = Some((snapshot.status, snapshot.position, Instant::now()));
    }
}
