//! Media controls backend for the Windows System Media Transport Controls.
//!
//! The controls come from a `MediaPlayer` whose own playback is never used, because that is how
//! a desktop app gets them without a window: Viper's window closes while it plays from the tray.

use super::{Command, Session, Snapshot, Status, TrackInfo, POLL_INTERVAL};
use crate::features::playback::RepeatMode;
use std::{
    sync::mpsc::Sender,
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::{Ref, Result, HSTRING},
    Foundation::{TimeSpan, TypedEventHandler},
    Media::{
        AutoRepeatModeChangeRequestedEventArgs, MediaPlaybackAutoRepeatMode, MediaPlaybackStatus,
        MediaPlaybackType, Playback::MediaPlayer, PlaybackPositionChangeRequestedEventArgs,
        ShuffleEnabledChangeRequestedEventArgs, SystemMediaTransportControls,
        SystemMediaTransportControlsButton, SystemMediaTransportControlsButtonPressedEventArgs,
        SystemMediaTransportControlsTimelineProperties,
    },
    Storage::{StorageFile, Streams::RandomAccessStreamReference},
    Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED},
};

// Rust guideline compliant 2026-10-09

/// How far the reported position may drift from the expected one before the timeline is resent.
const DRIFT: Duration = Duration::from_secs(2);

/// How far fast forward and rewind move, in microseconds: ten seconds, as in other players.
const SKIP_MICROS: i64 = 10_000_000;

/// Serve the transport controls until the app drops its media controls.
pub(super) fn run(session: Session) {
    // SAFETY: called once on this thread before any WinRT use; the result is ignored because a
    // thread already in the multithreaded apartment works just as well.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let player = match connect(&session.sender(), session.repaint.clone()) {
        Ok(player) => player,
        Err(error) => {
            eprintln!("Could not start the system media controls: {error}");
            return;
        }
    };
    let mut previous: Option<Snapshot> = None;
    let mut timeline = Timeline::default();
    while session.is_running() {
        session.apply_commands();
        let snapshot = session.snapshot();
        let track = previous
            .as_ref()
            .is_none_or(|previous| previous.track != snapshot.track)
            .then(|| session.track(snapshot.track));
        if let Err(error) = publish(&player, &snapshot, previous.as_ref(), track, &mut timeline) {
            eprintln!("Could not update the system media controls: {error}");
        }
        previous = Some(snapshot);
        thread::sleep(POLL_INTERVAL);
    }
}

/// The timeline last sent to Windows, which moves it on by itself while playing.
#[derive(Default)]
struct Timeline {
    /// Length of the current track; zero when unknown.
    length: Duration,
    /// Position sent and when, if anything has been sent.
    sent: Option<(Duration, Instant)>,
}

impl Timeline {
    /// Whether `snapshot`'s position is far from where Windows has moved the sent one to.
    fn drifted(&self, snapshot: &Snapshot) -> bool {
        let Some((position, at)) = self.sent else {
            return true;
        };
        let expected = if snapshot.status == Status::Playing {
            position + at.elapsed()
        } else {
            position
        };
        snapshot.position.abs_diff(expected) > DRIFT
    }
}

/// Create the player that owns the controls and route their requests to `sender`.
///
/// # Errors
/// Returns the WinRT error if Windows has no media controls to offer, such as on Server Core.
fn connect(
    sender: &Sender<Command>,
    repaint: crate::shared::repaint::Repaint,
) -> Result<MediaPlayer> {
    let player = MediaPlayer::new()?;
    // Without this the player would handle the buttons itself, for media it never plays.
    player.CommandManager()?.SetIsEnabled(false)?;
    let controls = player.SystemMediaTransportControls()?;
    controls.SetIsEnabled(true)?;
    controls
        .DisplayUpdater()?
        .SetType(MediaPlaybackType::Music)?;

    let send = {
        let sender = sender.clone();
        move |command: Command| {
            let _ = sender.send(command);
            repaint.request_repaint();
        }
    };
    let on_button = send.clone();
    controls.ButtonPressed(&TypedEventHandler::new(
        move |_: Ref<SystemMediaTransportControls>,
              args: Ref<SystemMediaTransportControlsButtonPressedEventArgs>| {
            let command = match args.ok()?.Button()? {
                SystemMediaTransportControlsButton::Play => Command::Play,
                SystemMediaTransportControlsButton::Pause => Command::Pause,
                SystemMediaTransportControlsButton::Stop => Command::Stop,
                SystemMediaTransportControlsButton::Next => Command::Next,
                SystemMediaTransportControlsButton::Previous => Command::Previous,
                SystemMediaTransportControlsButton::FastForward => Command::SeekBy(SKIP_MICROS),
                SystemMediaTransportControlsButton::Rewind => Command::SeekBy(-SKIP_MICROS),
                _ => return Ok(()),
            };
            on_button(command);
            Ok(())
        },
    ))?;
    let on_position = send.clone();
    controls.PlaybackPositionChangeRequested(&TypedEventHandler::new(
        move |_: Ref<SystemMediaTransportControls>,
              args: Ref<PlaybackPositionChangeRequestedEventArgs>| {
            let position = args.ok()?.RequestedPlaybackPosition()?;
            on_position(Command::SetPosition {
                track: None,
                position: from_time_span(position),
            });
            Ok(())
        },
    ))?;
    let on_shuffle = send.clone();
    controls.ShuffleEnabledChangeRequested(&TypedEventHandler::new(
        move |_: Ref<SystemMediaTransportControls>,
              args: Ref<ShuffleEnabledChangeRequestedEventArgs>| {
            on_shuffle(Command::SetShuffle(args.ok()?.RequestedShuffleEnabled()?));
            Ok(())
        },
    ))?;
    controls.AutoRepeatModeChangeRequested(&TypedEventHandler::new(
        move |_: Ref<SystemMediaTransportControls>,
              args: Ref<AutoRepeatModeChangeRequestedEventArgs>| {
            let repeat = match args.ok()?.RequestedAutoRepeatMode()? {
                MediaPlaybackAutoRepeatMode::Track => RepeatMode::One,
                MediaPlaybackAutoRepeatMode::List => RepeatMode::All,
                _ => RepeatMode::Off,
            };
            send(Command::SetRepeat(repeat));
            Ok(())
        },
    ))?;
    Ok(player)
}

/// Publish what changed since `previous`, and `track` when the track changed.
///
/// # Errors
/// Returns the WinRT error of the first update Windows refused.
fn publish(
    player: &MediaPlayer,
    snapshot: &Snapshot,
    previous: Option<&Snapshot>,
    track: Option<Option<TrackInfo>>,
    timeline: &mut Timeline,
) -> Result<()> {
    let controls = player.SystemMediaTransportControls()?;
    let track_changed = track.is_some();
    if let Some(track) = track {
        timeline.length = track
            .as_ref()
            .and_then(|track| track.duration)
            .unwrap_or_default();
        show_track(&controls, track)?;
    }
    let status_changed = previous.is_none_or(|state| state.status != snapshot.status);
    if status_changed {
        controls.SetPlaybackStatus(match snapshot.status {
            Status::Playing => MediaPlaybackStatus::Playing,
            Status::Paused => MediaPlaybackStatus::Paused,
            Status::Stopped => MediaPlaybackStatus::Stopped,
        })?;
    }
    let buttons = |state: &Snapshot| {
        (
            state.can_play,
            state.can_pause,
            state.can_go_next,
            state.can_go_previous,
            state.can_seek,
        )
    };
    if previous.is_none_or(|state| buttons(state) != buttons(snapshot)) {
        controls.SetIsPlayEnabled(snapshot.can_play)?;
        controls.SetIsPauseEnabled(snapshot.can_pause)?;
        controls.SetIsStopEnabled(snapshot.can_pause)?;
        controls.SetIsNextEnabled(snapshot.can_go_next)?;
        controls.SetIsPreviousEnabled(snapshot.can_go_previous)?;
        controls.SetIsFastForwardEnabled(snapshot.can_seek)?;
        controls.SetIsRewindEnabled(snapshot.can_seek)?;
    }
    if previous.is_none_or(|state| state.shuffle != snapshot.shuffle) {
        controls.SetShuffleEnabled(snapshot.shuffle)?;
    }
    if previous.is_none_or(|state| state.repeat != snapshot.repeat) {
        controls.SetAutoRepeatMode(match snapshot.repeat {
            RepeatMode::Off => MediaPlaybackAutoRepeatMode::None,
            RepeatMode::One => MediaPlaybackAutoRepeatMode::Track,
            RepeatMode::All => MediaPlaybackAutoRepeatMode::List,
        })?;
    }
    // Resend the timeline only after something other than time passing moved the position.
    if track_changed || status_changed || timeline.drifted(snapshot) {
        let seekable = if snapshot.can_seek {
            timeline.length
        } else {
            Duration::ZERO
        };
        let properties = SystemMediaTransportControlsTimelineProperties::new()?;
        properties.SetStartTime(TimeSpan::default())?;
        properties.SetEndTime(to_time_span(timeline.length))?;
        properties.SetMinSeekTime(TimeSpan::default())?;
        properties.SetMaxSeekTime(to_time_span(seekable))?;
        properties.SetPosition(to_time_span(snapshot.position))?;
        controls.UpdateTimelineProperties(&properties)?;
        timeline.sent = Some((snapshot.position, Instant::now()));
    }
    Ok(())
}

/// Show `track`'s title, artists, album, and cover, or clear them.
///
/// # Errors
/// Returns the WinRT error if Windows refuses the new details.
fn show_track(controls: &SystemMediaTransportControls, track: Option<TrackInfo>) -> Result<()> {
    let display = controls.DisplayUpdater()?;
    let Some(track) = track else {
        display.ClearAll()?;
        display.SetType(MediaPlaybackType::Music)?;
        return display.Update();
    };
    display.SetType(MediaPlaybackType::Music)?;
    let music = display.MusicProperties()?;
    music.SetTitle(&HSTRING::from(track.title))?;
    music.SetArtist(&HSTRING::from(track.artist))?;
    music.SetAlbumArtist(&HSTRING::from(track.album_artist))?;
    music.SetAlbumTitle(&HSTRING::from(track.album))?;
    let thumbnail = track.artwork.and_then(|path| {
        let file = StorageFile::GetFileFromPathAsync(&HSTRING::from(&*path))
            .and_then(|operation| operation.join())
            .ok()?;
        RandomAccessStreamReference::CreateFromFile(&file).ok()
    });
    display.SetThumbnail(thumbnail.as_ref())?;
    display.Update()
}

/// Convert a duration to the 100-nanosecond ticks WinRT counts in.
fn to_time_span(duration: Duration) -> TimeSpan {
    TimeSpan {
        Duration: i64::try_from(duration.as_nanos() / 100).unwrap_or(i64::MAX),
    }
}

/// Convert WinRT's 100-nanosecond ticks to a duration, treating negative ones as zero.
fn from_time_span(span: TimeSpan) -> Duration {
    Duration::from_nanos(
        u64::try_from(span.Duration)
            .unwrap_or(0)
            .saturating_mul(100),
    )
}
