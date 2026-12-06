//! Media controls backend that serves MPRIS on the desktop session bus.

use super::{Command, Session, Snapshot, Status, TrackInfo, POLL_INTERVAL};
use crate::features::playback::RepeatMode;
use mpris_server::{LoopStatus, Metadata, PlaybackStatus, Player, Time, TrackId};
use std::{sync::mpsc::Sender, time::Duration};

// Rust guideline compliant 2026-10-09

/// Prefix of the MPRIS track IDs, which end in the track's library index.
const TRACK_ID_PREFIX: &str = "/org/viper/music/track/";

/// Serve MPRIS until the app drops its media controls.
pub(super) fn run(session: Session) {
    smol::block_on(async move {
        let player = match Player::builder("viper")
            .identity("Viper")
            .desktop_entry("viper")
            .can_quit(false)
            .can_raise(false)
            .can_control(true)
            .build()
            .await
        {
            Ok(player) => player,
            Err(error) => {
                eprintln!("Could not start MPRIS service: {error}");
                return;
            }
        };
        connect_commands(&player, &session.sender());
        let mut previous: Option<Snapshot> = None;
        let run_task = player.run();
        futures_lite::future::or(run_task, async {
            while session.is_running() {
                session.apply_commands();
                let snapshot = session.snapshot();
                let metadata = previous
                    .as_ref()
                    .is_none_or(|previous| previous.track != snapshot.track)
                    .then(|| metadata(session.track(snapshot.track)));
                publish(&player, &snapshot, previous.as_ref(), metadata).await;
                previous = Some(snapshot);
                smol::Timer::after(POLL_INTERVAL).await;
            }
        })
        .await;
    });
}

/// Forward each D-Bus method call to the polling loop as a command.
fn connect_commands(player: &Player, sender: &Sender<Command>) {
    macro_rules! forward {
        ($connect:ident($($argument:pat_param),*) => $command:expr) => {{
            let sender = sender.clone();
            player.$connect(move |_, $($argument),*| {
                if let Some(command) = $command {
                    let _ = sender.send(command);
                }
            });
        }};
    }
    forward!(connect_next() => Some(Command::Next));
    forward!(connect_previous() => Some(Command::Previous));
    forward!(connect_play() => Some(Command::Play));
    forward!(connect_pause() => Some(Command::Pause));
    forward!(connect_play_pause() => Some(Command::PlayPause));
    forward!(connect_stop() => Some(Command::Stop));
    forward!(connect_seek(offset) => Some(Command::SeekBy(offset.as_micros())));
    // MPRIS ignores a position meant for a track that is no longer playing.
    forward!(connect_set_position(track_id, position) => track_id
    .as_str()
    .strip_prefix(TRACK_ID_PREFIX)
    .and_then(|index| index.parse().ok())
    .map(|track| Command::SetPosition {
        track: Some(track),
        position: Duration::from_micros(u64::try_from(position.as_micros()).unwrap_or(0)),
    }));
    forward!(connect_set_volume(volume) => Some(Command::SetVolume(volume)));
    forward!(connect_set_shuffle(shuffle) => Some(Command::SetShuffle(shuffle)));
    forward!(connect_set_loop_status(status) => Some(Command::SetRepeat(match status {
        LoopStatus::Track => RepeatMode::One,
        LoopStatus::Playlist => RepeatMode::All,
        LoopStatus::None => RepeatMode::Off,
    })));
}

/// Publish the properties that changed since `previous`, and `metadata` when the track changed.
async fn publish(
    player: &Player,
    snapshot: &Snapshot,
    previous: Option<&Snapshot>,
    metadata: Option<Metadata>,
) {
    if let Some(metadata) = metadata {
        let _ = player.set_metadata(metadata).await;
    }
    let changed =
        |field: fn(&Snapshot) -> bool| previous.is_none_or(|state| field(state) != field(snapshot));
    if previous.is_none_or(|state| state.status != snapshot.status) {
        let _ = player
            .set_playback_status(match snapshot.status {
                Status::Playing => PlaybackStatus::Playing,
                Status::Paused => PlaybackStatus::Paused,
                Status::Stopped => PlaybackStatus::Stopped,
            })
            .await;
    }
    if previous.is_none_or(|state| state.volume != snapshot.volume) {
        let _ = player.set_volume(snapshot.volume).await;
    }
    if previous.is_none_or(|state| state.repeat != snapshot.repeat) {
        let _ = player
            .set_loop_status(match snapshot.repeat {
                RepeatMode::Off => LoopStatus::None,
                RepeatMode::One => LoopStatus::Track,
                RepeatMode::All => LoopStatus::Playlist,
            })
            .await;
    }
    if changed(|state| state.shuffle) {
        let _ = player.set_shuffle(snapshot.shuffle).await;
    }
    if changed(|state| state.can_go_next) {
        let _ = player.set_can_go_next(snapshot.can_go_next).await;
    }
    if changed(|state| state.can_go_previous) {
        let _ = player.set_can_go_previous(snapshot.can_go_previous).await;
    }
    if changed(|state| state.can_play) {
        let _ = player.set_can_play(snapshot.can_play).await;
    }
    if changed(|state| state.can_pause) {
        let _ = player.set_can_pause(snapshot.can_pause).await;
    }
    if changed(|state| state.can_seek) {
        let _ = player.set_can_seek(snapshot.can_seek).await;
    }
    player.set_position(Time::from_micros(
        i64::try_from(snapshot.position.as_micros()).unwrap_or(i64::MAX),
    ));
}

/// The MPRIS metadata of `track`, or the no-track metadata.
fn metadata(track: Option<TrackInfo>) -> Metadata {
    let Some(track) = track else {
        return Metadata::builder().trackid(TrackId::NO_TRACK).build();
    };
    let id =
        TrackId::try_from(format!("{TRACK_ID_PREFIX}{}", track.index)).unwrap_or(TrackId::NO_TRACK);
    let mut metadata = Metadata::builder().trackid(id).title(track.title);
    if !track.artist.is_empty() {
        metadata = metadata.artist([track.artist]);
    }
    if !track.album_artist.is_empty() {
        metadata = metadata.album_artist([track.album_artist]);
    }
    if !track.album.is_empty() {
        metadata = metadata.album(track.album);
    }
    if let Some(url) = track
        .artwork
        .and_then(|path| url::Url::from_file_path(&*path).ok())
    {
        metadata = metadata.art_url(String::from(url));
    }
    if let Some(duration) = track.duration {
        metadata = metadata.length(Time::from_micros(
            i64::try_from(duration.as_micros()).unwrap_or(i64::MAX),
        ));
    }
    metadata.build()
}
