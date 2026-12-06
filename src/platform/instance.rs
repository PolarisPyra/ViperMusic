//! Lets a second launch ask the running instance to show its window.
//!
//! The instance listens on a local socket: a Unix domain socket in the user's runtime directory,
//! or a named pipe on Windows.

use interprocess::local_socket::{
    prelude::*, GenericFilePath, GenericNamespaced, ListenerOptions, Name, Stream,
};
use std::{env, io, path::PathBuf};

// Rust guideline compliant 2026-10-09

/// Socket the running instance listens on, private to the current user.
fn socket_name() -> io::Result<Name<'static>> {
    if cfg!(windows) {
        // Named pipes share one namespace across the machine, so the name carries the user's.
        let user = env::var("USERNAME").unwrap_or_default();
        format!("viper-music-{user}").to_ns_name::<GenericNamespaced>()
    } else {
        env::var_os("XDG_RUNTIME_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(env::temp_dir)
            .join("viper-music.sock")
            .to_fs_name::<GenericFilePath>()
    }
}

/// Ask the running instance to show its window.
///
/// # Errors
///
/// Returns an I/O error if no instance is listening.
pub fn show_running() -> io::Result<()> {
    Stream::connect(socket_name()?).map(drop)
}

/// Call `on_launch` from a background thread each time another launch connects.
///
/// Only call this while holding the single-instance lock, since it replaces any stale socket.
pub(crate) fn listen(on_launch: impl Fn() + Send + 'static) {
    let listener = socket_name().and_then(|name| {
        ListenerOptions::new()
            .name(name)
            .try_overwrite(true)
            .create_sync()
    });
    let listener = match listener {
        Ok(listener) => listener,
        Err(error) => {
            eprintln!("Cannot listen for other launches: {error}");
            return;
        }
    };
    let spawned = std::thread::Builder::new()
        .name("viper-instance".into())
        .spawn(move || {
            for stream in listener.incoming() {
                if stream.is_ok() {
                    on_launch();
                }
            }
        });
    if let Err(error) = spawned {
        eprintln!("Cannot listen for other launches: {error}");
    }
}
