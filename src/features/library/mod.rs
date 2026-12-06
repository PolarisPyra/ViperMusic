//! Audio library models, scanning, metadata caches, and filesystem watching.
mod audio;
pub(crate) mod background;
pub mod cache;
mod model;
mod modifications;
mod scanner;
pub(crate) mod smb;
mod smb_cache;
mod smb_reader;
pub(crate) mod sorting;
pub(crate) mod state;
pub(crate) mod symphonia;
mod tag_reader;
pub mod watcher;

pub(crate) use audio::{album_key, is_audio_path, is_smb_path};
pub use model::{
    Album, AlbumIndex, AudioProperties, DiscoveredTracks, Library, ScanProgress, Track,
};
pub use modifications::{merge_discovered_tracks, remove_library_tracks, retag_library_tracks};
pub(crate) use scanner::{read_track, scan_library_with_auth};
pub use scanner::{scan_added_tracks, scan_library};
