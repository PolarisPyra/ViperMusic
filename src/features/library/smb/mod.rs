//! SMB shares addressed by `smb://server/share/path` URLs, which is how library paths store them.
//!
//! Linux talks to the server through Pavão. Windows and macOS connect the share with the system's
//! own SMB client and then read it like any other folder, so credentials reach the OS once.
//! Credentials use redacted secret wrappers while held in application memory.

use secrecy::SecretString;
use std::{
    fs::File,
    io::{self, Read, Seek},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
};
use thiserror::Error;

#[cfg(target_os = "linux")]
#[path = "pavao.rs"]
mod transport;
#[cfg(not(target_os = "linux"))]
#[path = "native.rs"]
mod transport;

// Rust guideline compliant 2026-10-09

/// Counter that keeps staging folders of one process apart.
static TEMP_ID: AtomicU64 = AtomicU64::new(0);

/// Account used to sign in to an SMB server.
#[derive(Clone, Default)]
pub(crate) struct SmbAuth {
    pub username: String,
    pub password: SecretString,
    pub workgroup: String,
}

/// Failures that can occur while validating or accessing an SMB share.
#[derive(Debug, Error)]
pub(crate) enum SmbAccessError {
    /// The URL does not include a valid server and share.
    #[error("Enter an SMB server and share, for example smb://server/Music")]
    InvalidUrl,
    /// Credentials were embedded in the URL instead of supplied separately.
    #[error("Enter the server and share without embedding credentials")]
    CredentialsInUrl,
    /// An SMB path could not be represented as UTF-8.
    #[error("SMB path is not valid UTF-8")]
    InvalidPathEncoding,
    /// The system's SMB client rejected a connection or remote operation.
    #[error("SMB operation failed: {0}")]
    Native(#[source] transport::Error),
    /// A local staging operation failed.
    #[error("Local SMB staging failed: {0}")]
    Io(#[from] io::Error),
}

/// An `smb://` URL split into its server, share, and path on the share.
struct SharePath {
    server: String,
    /// Share name with a leading slash, such as `/Music`.
    share: String,
    /// Path on the share with a leading slash, such as `/Albums/track.flac`.
    path: String,
}

impl SharePath {
    /// Split an `smb://server/share/path` URL into its parts.
    ///
    /// # Errors
    /// Returns [`SmbAccessError::InvalidUrl`] or [`SmbAccessError::CredentialsInUrl`] for URLs
    /// without a server and share, or with a user name in them.
    fn parse(url: &str) -> Result<Self, SmbAccessError> {
        let remainder = url
            .strip_prefix("smb://")
            .ok_or(SmbAccessError::InvalidUrl)?;
        let (server, path) = remainder
            .split_once('/')
            .ok_or(SmbAccessError::InvalidUrl)?;
        let (share, path) = path.split_once('/').unwrap_or((path, ""));
        if server.is_empty() || share.is_empty() || server.contains('@') {
            return Err(SmbAccessError::CredentialsInUrl);
        }
        Ok(Self {
            server: server.to_owned(),
            share: format!("/{share}"),
            path: format!("/{path}"),
        })
    }

    /// Parse a library path that holds an `smb://` URL.
    ///
    /// # Errors
    /// Returns an error if the path isn't UTF-8 or isn't a valid share URL.
    fn of(path: &Path) -> Result<Self, SmbAccessError> {
        Self::parse(path.to_str().ok_or(SmbAccessError::InvalidPathEncoding)?)
    }

    /// Share name without its leading slash.
    fn share_name(&self) -> &str {
        self.share.trim_start_matches('/')
    }
}

/// What a directory listing entry is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum EntryKind {
    Directory,
    File,
    /// Links, printers, and anything else the scan skips.
    Other,
}

/// One entry of a remote directory listing.
struct Entry {
    name: String,
    kind: EntryKind,
    /// Size and change times that tell whether a cached read of the file is still current.
    fingerprint: Option<String>,
}

/// A connection to one share, reused for every file read while it lives.
pub(crate) struct SmbSession {
    share: transport::Share,
}

impl SmbSession {
    /// Connect to the share named by `root`.
    ///
    /// # Errors
    /// Returns an error if the URL is invalid or the server refuses the connection.
    pub(crate) fn new(root: &str, auth: &SmbAuth) -> Result<Self, SmbAccessError> {
        let target = SharePath::parse(root)?;
        Ok(Self {
            share: transport::Share::connect(&target, auth).map_err(SmbAccessError::Native)?,
        })
    }

    /// Open the remote file a library path names.
    ///
    /// # Errors
    /// Returns an error if the path is invalid or the file can't be opened.
    fn open(&self, path: &Path) -> Result<impl Read + Seek + '_, SmbAccessError> {
        let parsed = SharePath::of(path)?;
        self.share
            .open(&parsed.path)
            .map_err(SmbAccessError::Native)
    }

    /// Read the tags of the remote file at `path` without copying it whole.
    ///
    /// # Errors
    /// Returns an error if the file can't be opened, is empty, or its tags can't be parsed.
    pub(super) fn read_metadata(
        &self,
        path: &Path,
    ) -> Result<super::tag_reader::TrackMetadata, super::tag_reader::ReaderMetadataError> {
        let remote = self
            .open(path)
            .map_err(|error| super::tag_reader::ReaderMetadataError::Failed(error.to_string()))?;
        super::tag_reader::read_metadata_from_reader(
            super::smb_reader::SmbReader::new(remote),
            path,
        )
    }

    /// Copy the remote file at `path` into a new temporary folder so a decoder can open it.
    ///
    /// # Errors
    /// Returns an error if the remote file can't be read or the local copy can't be written.
    pub(crate) fn stage_file(&self, path: &Path) -> Result<PathBuf, SmbAccessError> {
        let mut remote = self.open(path)?;
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("track.audio");
        let temp_dir = std::env::temp_dir().join(format!(
            "viper-smb-{}-{}",
            std::process::id(),
            TEMP_ID.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&temp_dir)?;
        let temp = temp_dir.join(name);
        let mut local = File::create(&temp)?;
        if let Err(error) = io::copy(&mut remote, &mut local) {
            let _ = std::fs::remove_file(&temp);
            let _ = std::fs::remove_dir(&temp_dir);
            return Err(SmbAccessError::Io(error));
        }
        Ok(temp)
    }
}

/// Check that `url` names a server and share.
///
/// # Errors
/// Returns an error describing what the URL is missing.
pub(crate) fn validate_url(url: &str) -> Result<(), SmbAccessError> {
    SharePath::parse(url).map(|_| ())
}

/// An audio file found on a share.
pub(crate) struct SmbEntry {
    pub path: PathBuf,
    pub fingerprint: Option<String>,
}

/// List every audio file under `root`, sorted by path.
///
/// Returns an empty list once `cancel` is set.
///
/// # Errors
/// Returns an error if the share can't be reached or a folder can't be listed.
pub(crate) fn scan(
    root: &str,
    auth: &SmbAuth,
    cancel: &AtomicBool,
) -> Result<Vec<SmbEntry>, SmbAccessError> {
    let target = SharePath::parse(root)?;
    let share = transport::Share::connect(&target, auth).map_err(SmbAccessError::Native)?;
    let mut files = Vec::new();
    let mut directories = vec![target.path.clone()];
    while let Some(directory) = directories.pop() {
        if cancel.load(Ordering::Relaxed) {
            return Ok(Vec::new());
        }
        let entries = share.list(&directory).map_err(SmbAccessError::Native)?;
        for Entry {
            name,
            kind,
            fingerprint,
        } in entries
        {
            if name.is_empty() || name == "." || name == ".." {
                continue;
            }
            let path = format!("{}/{}", directory.trim_end_matches('/'), name);
            match kind {
                EntryKind::Directory => directories.push(path),
                EntryKind::File if super::is_audio_path(Path::new(&name)) => {
                    files.push(SmbEntry {
                        path: PathBuf::from(format!(
                            "smb://{}/{}/{}",
                            target.server,
                            target.share_name(),
                            path.trim_start_matches('/')
                        )),
                        fingerprint,
                    });
                }
                EntryKind::File | EntryKind::Other => {}
            }
        }
    }
    files.sort_by(|left, right| left.path.cmp(&right.path));
    Ok(files)
}

/// Copy the remote file at `path` to a temporary local file, connecting just for it.
///
/// # Errors
/// Returns an error if the share can't be reached or the file can't be copied.
pub(crate) fn stage_file(path: &Path, auth: &SmbAuth) -> Result<PathBuf, SmbAccessError> {
    let session = SmbSession::new(
        path.to_str().ok_or(SmbAccessError::InvalidPathEncoding)?,
        auth,
    )?;
    session.stage_file(path)
}

#[cfg(test)]
mod tests {
    use super::{validate_url, SharePath, SmbAccessError};

    #[test]
    fn share_urls_split_into_server_share_and_path() {
        let parsed = SharePath::parse("smb://nas/Music/Albums/a.flac").expect("valid URL");
        assert_eq!(parsed.server, "nas");
        assert_eq!(parsed.share_name(), "Music");
        assert_eq!(parsed.path, "/Albums/a.flac");

        let root = SharePath::parse("smb://nas/Music").expect("valid URL");
        assert_eq!(root.path, "/");
    }

    #[test]
    fn urls_without_a_share_or_with_a_user_are_refused() {
        assert!(matches!(
            validate_url("smb://nas"),
            Err(SmbAccessError::InvalidUrl)
        ));
        assert!(matches!(
            validate_url("smb://me@nas/Music"),
            Err(SmbAccessError::CredentialsInUrl)
        ));
        assert!(validate_url("/home/me/Music").is_err());
    }
}
