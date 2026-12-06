//! SMB transport that speaks to the server directly through Pavão (libsmbclient).

use super::{Entry, EntryKind, SharePath, SmbAuth};
use pavao::{SmbClient, SmbCredentials, SmbDirentType, SmbOpenOptions, SmbOptions};
use secrecy::ExposeSecret;
use std::{
    io::{Read, Seek},
    time::UNIX_EPOCH,
};

// Rust guideline compliant 2026-10-09

/// Errors libsmbclient reports.
pub(super) type Error = pavao::SmbError;

/// A libsmbclient session with one share.
pub(super) struct Share {
    client: SmbClient,
}

impl Share {
    /// Sign in to the share `target` names.
    ///
    /// # Errors
    /// Returns an error if libsmbclient can't create the session.
    pub(super) fn connect(target: &SharePath, auth: &SmbAuth) -> Result<Self, Error> {
        let client = SmbClient::new(
            SmbCredentials::default()
                .server(format!("smb://{}", target.server))
                .share(&target.share)
                .username(&auth.username)
                .password(auth.password.expose_secret())
                .workgroup(&auth.workgroup),
            SmbOptions::default(),
        )?;
        Ok(Self { client })
    }

    /// Open the file at `path` on the share for reading.
    ///
    /// # Errors
    /// Returns an error if the server can't open the file.
    pub(super) fn open(&self, path: &str) -> Result<impl Read + Seek + '_, Error> {
        self.client
            .open_with(path, SmbOpenOptions::default().read(true))
    }

    /// List the folder at `path` on the share.
    ///
    /// # Errors
    /// Returns an error if the server can't list the folder.
    pub(super) fn list(&self, path: &str) -> Result<Vec<Entry>, Error> {
        // Get validation data in the directory listing rather than statting each file.
        // Older servers can still scan without caching if readdirplus is unavailable.
        match self.client.list_dirplus(path) {
            Ok(entries) => Ok(entries
                .into_iter()
                .map(|entry| {
                    let fingerprint = entry
                        .mtime
                        .duration_since(UNIX_EPOCH)
                        .ok()
                        .filter(|modified| !modified.is_zero())
                        .map(|modified| {
                            format!(
                                "{}:{}:{:?}",
                                entry.size,
                                modified.as_nanos(),
                                entry
                                    .ctime
                                    .duration_since(UNIX_EPOCH)
                                    .ok()
                                    .map(|time| time.as_nanos())
                            )
                        });
                    Entry {
                        name: entry.name().to_owned(),
                        kind: kind(entry.get_type()),
                        fingerprint,
                    }
                })
                .collect()),
            Err(_) => Ok(self
                .client
                .list_dir(path)?
                .into_iter()
                .map(|entry| Entry {
                    name: entry.name().to_owned(),
                    kind: kind(entry.get_type()),
                    fingerprint: None,
                })
                .collect()),
        }
    }
}

/// Map a libsmbclient entry type to the kinds the scan tells apart.
fn kind(kind: SmbDirentType) -> EntryKind {
    match kind {
        SmbDirentType::Dir => EntryKind::Directory,
        SmbDirentType::File => EntryKind::File,
        SmbDirentType::Workgroup
        | SmbDirentType::Server
        | SmbDirentType::FileShare
        | SmbDirentType::PrinterShare
        | SmbDirentType::CommsShare
        | SmbDirentType::IpcShare
        | SmbDirentType::Link => EntryKind::Other,
    }
}
