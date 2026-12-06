//! Audio playback state, queue controls, and desktop media integration.
pub(crate) mod media_controls;
mod player;

pub use player::Playback;
pub(crate) use player::RepeatMode;
