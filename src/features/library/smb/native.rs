//! SMB transport that connects the share with the system's own client and reads it as a folder.
//!
//! Windows signs in to `\\server\share` with `WNetAddConnection2W`; macOS mounts the share
//! through NetFS, reusing a mount the user already has.

use super::{Entry, EntryKind, SharePath, SmbAuth};
use std::{
    fs::{self, File},
    io,
    path::PathBuf,
    time::UNIX_EPOCH,
};

// Rust guideline compliant 2026-10-09

/// Errors the system reports while connecting to or reading the share.
pub(super) type Error = io::Error;

/// A share the system has connected, read through its local path.
pub(super) struct Share {
    root: PathBuf,
}

impl Share {
    /// Connect the share `target` names, signing in with `auth`.
    ///
    /// # Errors
    /// Returns the system's error if it can't connect or mount the share.
    pub(super) fn connect(target: &SharePath, auth: &SmbAuth) -> Result<Self, Error> {
        Ok(Self {
            root: connect(target, auth)?,
        })
    }

    /// Local path of `path` on the share.
    fn local(&self, path: &str) -> PathBuf {
        let mut local = self.root.clone();
        local.extend(path.split('/').filter(|part| !part.is_empty()));
        local
    }

    /// Open the file at `path` on the share for reading.
    ///
    /// # Errors
    /// Returns an error if the file can't be opened.
    pub(super) fn open(&self, path: &str) -> Result<File, Error> {
        File::open(self.local(path))
    }

    /// List the folder at `path` on the share.
    ///
    /// # Errors
    /// Returns an error if the folder can't be listed.
    pub(super) fn list(&self, path: &str) -> Result<Vec<Entry>, Error> {
        fs::read_dir(self.local(path))?
            .map(|entry| {
                let entry = entry?;
                let kind = entry.file_type()?;
                let kind = if kind.is_dir() {
                    EntryKind::Directory
                } else if kind.is_file() {
                    EntryKind::File
                } else {
                    EntryKind::Other
                };
                let fingerprint = (kind == EntryKind::File)
                    .then(|| entry.metadata().ok())
                    .flatten()
                    .and_then(|metadata| {
                        let modified = metadata.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
                        (!modified.is_zero())
                            .then(|| format!("{}:{}", metadata.len(), modified.as_nanos()))
                    });
                Ok(Entry {
                    name: entry.file_name().to_string_lossy().into_owned(),
                    kind,
                    fingerprint,
                })
            })
            .collect()
    }
}

/// Sign in to `\\server\share` and return that UNC path.
///
/// An empty user name keeps the Windows sign-in, which is how domain and saved credentials work.
///
/// # Errors
/// Returns the Windows error if the server refuses the credentials or can't be reached.
#[cfg(windows)]
fn connect(target: &SharePath, auth: &SmbAuth) -> io::Result<PathBuf> {
    use secrecy::ExposeSecret;
    use std::{ffi::OsStr, os::windows::ffi::OsStrExt};
    use windows_sys::Win32::{
        Foundation::{ERROR_SESSION_CREDENTIAL_CONFLICT, NO_ERROR},
        NetworkManagement::WNet::{WNetAddConnection2W, NETRESOURCEW, RESOURCETYPE_DISK},
    };

    /// Encode `text` as the NUL-terminated UTF-16 Windows expects.
    fn wide(text: &str) -> Vec<u16> {
        OsStr::new(text).encode_wide().chain([0]).collect()
    }

    let unc = format!(r"\\{}\{}", target.server, target.share_name());
    if auth.username.is_empty() {
        return Ok(PathBuf::from(unc));
    }
    let user = if auth.workgroup.is_empty() {
        auth.username.clone()
    } else {
        format!(r"{}\{}", auth.workgroup, auth.username)
    };
    let mut remote = wide(&unc);
    let user = wide(&user);
    let mut password = wide(auth.password.expose_secret());
    let resource = NETRESOURCEW {
        dwType: RESOURCETYPE_DISK,
        lpRemoteName: remote.as_mut_ptr(),
        ..Default::default()
    };
    // SAFETY: `resource` points at a NUL-terminated remote name that outlives the call, and the
    // password and user name are NUL-terminated UTF-16 buffers that also outlive it.
    let status = unsafe { WNetAddConnection2W(&resource, password.as_ptr(), user.as_ptr(), 0) };
    password.fill(0);
    drop(password);
    match status {
        // A connection under another account already exists; Windows reuses it for the share.
        NO_ERROR | ERROR_SESSION_CREDENTIAL_CONFLICT => Ok(PathBuf::from(unc)),
        code => Err(io::Error::from_raw_os_error(code as i32)),
    }
}

/// Mount `smb://server/share` through NetFS, or find where it is already mounted.
///
/// # Errors
/// Returns an error if NetFS can't mount the share, such as for wrong credentials.
#[cfg(target_os = "macos")]
fn connect(target: &SharePath, auth: &SmbAuth) -> io::Result<PathBuf> {
    if let Some(mounted) = macos::mounted(&target.server, target.share_name()) {
        return Ok(mounted);
    }
    macos::mount(&target.server, target.share_name(), auth)?;
    macos::mounted(&target.server, target.share_name()).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "the share was mounted but its folder could not be found",
        )
    })
}

#[cfg(target_os = "macos")]
mod macos {
    use super::SmbAuth;
    use core_foundation::{
        base::TCFType, boolean::CFBoolean, dictionary::CFMutableDictionary, string::CFString,
        url::CFURL,
    };
    use core_foundation_sys::{
        array::CFArrayRef, base::CFRelease, dictionary::CFMutableDictionaryRef,
        string::CFStringRef, url::CFURLRef,
    };
    use secrecy::ExposeSecret;
    use std::{ffi::CStr, io, path::PathBuf, ptr};

    #[link(name = "NetFS", kind = "framework")]
    unsafe extern "C" {
        fn NetFSMountURLSync(
            url: CFURLRef,
            mountpath: CFURLRef,
            user: CFStringRef,
            passwd: CFStringRef,
            open_options: CFMutableDictionaryRef,
            mount_options: CFMutableDictionaryRef,
            mountpoints: *mut CFArrayRef,
        ) -> i32;
    }

    /// Characters a URL may carry unescaped in a host or path segment.
    fn escape(text: &str) -> String {
        text.bytes()
            .map(|byte| match byte {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                    char::from(byte).to_string()
                }
                _ => format!("%{byte:02X}"),
            })
            .collect()
    }

    /// Undo the percent-escapes macOS uses in a mount's source name.
    fn unescape(text: &str) -> String {
        let bytes = text.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut index = 0;
        while index < bytes.len() {
            let decoded = (bytes[index] == b'%')
                .then(|| text.get(index + 1..index + 3))
                .flatten()
                .and_then(|hex| u8::from_str_radix(hex, 16).ok());
            match decoded {
                Some(byte) => {
                    out.push(byte);
                    index += 3;
                }
                None => {
                    out.push(bytes[index]);
                    index += 1;
                }
            }
        }
        String::from_utf8_lossy(&out).into_owned()
    }

    /// Whether an smbfs source name such as `//user@server/share` names `server` and `share`.
    pub(super) fn names_share(source: &str, server: &str, share: &str) -> bool {
        let Some(source) = source.strip_prefix("//") else {
            return false;
        };
        let (host, name) = source.split_once('/').unwrap_or((source, ""));
        let host = host.rsplit_once('@').map_or(host, |(_, host)| host);
        host.eq_ignore_ascii_case(server) && unescape(name).eq_ignore_ascii_case(share)
    }

    /// Find the folder where `server`'s `share` is already mounted.
    pub(super) fn mounted(server: &str, share: &str) -> Option<PathBuf> {
        let mut mounts: *mut libc::statfs = ptr::null_mut();
        // SAFETY: `getmntinfo` points `mounts` at a buffer it owns and returns its length.
        let count = unsafe { libc::getmntinfo(&mut mounts, libc::MNT_NOWAIT) };
        if mounts.is_null() || count <= 0 {
            return None;
        }
        // SAFETY: `getmntinfo` returned `count` valid entries at `mounts`, which stay valid until
        // the next call on this thread.
        let mounts = unsafe { std::slice::from_raw_parts(mounts, count as usize) };
        mounts.iter().find_map(|mount| {
            // SAFETY: the kernel fills these fields with NUL-terminated strings.
            let (kind, source, folder) = unsafe {
                (
                    CStr::from_ptr(mount.f_fstypename.as_ptr()),
                    CStr::from_ptr(mount.f_mntfromname.as_ptr()),
                    CStr::from_ptr(mount.f_mntonname.as_ptr()),
                )
            };
            (kind.to_bytes() == b"smbfs" && names_share(&source.to_string_lossy(), server, share))
                .then(|| PathBuf::from(folder.to_string_lossy().into_owned()))
        })
    }

    /// Mount `server`'s `share` under /Volumes without showing any dialogs.
    ///
    /// # Errors
    /// Returns the NetFS error if the mount fails.
    pub(super) fn mount(server: &str, share: &str, auth: &SmbAuth) -> io::Result<()> {
        let url = format!("smb://{}/{}", escape(server), escape(share));
        let text = CFString::new(&url);
        // SAFETY: `text` is a live string, and a null base makes the URL absolute.
        let url = unsafe {
            core_foundation::url::CFURLCreateWithString(
                core_foundation_sys::base::kCFAllocatorDefault,
                text.as_concrete_TypeRef(),
                ptr::null(),
            )
        };
        if url.is_null() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "the share URL is not valid",
            ));
        }
        // SAFETY: `url` is a new, non-null URL this function owns, as Create functions return.
        let url = unsafe { CFURL::wrap_under_create_rule(url) };
        let mut open_options =
            CFMutableDictionary::<CFString, core_foundation::base::CFType>::new();
        // NetFS's kNAUIOptionKey set to kNAUIOptionNoUI: fail instead of asking with a dialog.
        open_options.set(
            CFString::from_static_string("UIOption"),
            CFString::from_static_string("NoUI").as_CFType(),
        );
        let user = (!auth.username.is_empty()).then(|| {
            CFString::new(&if auth.workgroup.is_empty() {
                auth.username.clone()
            } else {
                format!("{};{}", auth.workgroup, auth.username)
            })
        });
        if user.is_none() {
            // NetFS's kNetFSUseGuestKey: sign in as a guest when no user is given.
            open_options.set(
                CFString::from_static_string("Guest"),
                CFBoolean::true_value().as_CFType(),
            );
        }
        let password = user
            .as_ref()
            .map(|_| CFString::new(auth.password.expose_secret()));
        let mut mountpoints: CFArrayRef = ptr::null();
        // SAFETY: every reference passed is a live Core Foundation object or null where NetFS
        // allows it, and `mountpoints` is released below when NetFS sets it.
        let status = unsafe {
            NetFSMountURLSync(
                url.as_concrete_TypeRef(),
                ptr::null(),
                user.as_ref()
                    .map_or(ptr::null(), TCFType::as_concrete_TypeRef),
                password
                    .as_ref()
                    .map_or(ptr::null(), TCFType::as_concrete_TypeRef),
                open_options.as_concrete_TypeRef(),
                ptr::null_mut(),
                &mut mountpoints,
            )
        };
        if !mountpoints.is_null() {
            // SAFETY: NetFS returns the array with a +1 retain count that this call owns.
            unsafe { CFRelease(mountpoints.cast()) };
        }
        match status {
            0 | libc::EEXIST => Ok(()),
            code => Err(io::Error::from_raw_os_error(code)),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::names_share;

        #[test]
        fn mount_sources_match_their_share_regardless_of_user_and_case() {
            assert!(names_share("//me@NAS/Music", "nas", "music"));
            assert!(names_share("//nas/My%20Music", "nas", "My Music"));
            assert!(!names_share("//nas/Movies", "nas", "Music"));
        }
    }
}
