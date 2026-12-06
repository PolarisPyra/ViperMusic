//! How this copy of Viper Music was installed, and how it replaces itself with a newer release.
//!
//! Each platform ships one release asset that installed copies update from:
//!
//! - Linux: the AppImage, moved over the running one.
//! - Windows: the program file. Windows lets a running program be renamed but not overwritten, so
//!   the old one moves aside and is deleted at the next start.
//! - macOS: the app bundle, zipped. The new bundle is unpacked beside the running one and swapped in.
//!
//! Only release builds made for installing can replace themselves: an AppImage on Linux, and on the
//! other platforms a build compiled with `VIPER_SELF_UPDATE` set, which `scripts/build.sh` does.
//! Copies that cannot, such as a source build, only report new releases.

use anyhow::{ensure, Context};
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

// Rust guideline compliant 2026-10-09

/// How this copy was installed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// A Linux AppImage.
    AppImage,
    /// A Windows program file.
    Executable,
    /// A macOS app bundle.
    AppBundle,
}

/// An installed copy of Viper Music that can replace itself.
#[derive(Clone, Debug)]
pub(crate) struct Package {
    kind: Kind,
    /// The file or bundle that updates replace.
    path: PathBuf,
    /// The program to start after an update.
    executable: PathBuf,
}

impl Package {
    /// The running copy, if it can replace itself.
    ///
    /// A copy in a folder the user cannot write to, such as one installed for all users, cannot.
    pub(crate) fn current() -> Option<Self> {
        if cfg!(debug_assertions) {
            return None;
        }
        let package = if cfg!(target_os = "linux") {
            let path = env::var_os("APPIMAGE")
                .map(PathBuf::from)
                .filter(|path| path.is_file())?;
            Self {
                kind: Kind::AppImage,
                executable: path.clone(),
                path,
            }
        } else {
            option_env!("VIPER_SELF_UPDATE")?;
            let executable = env::current_exe().ok()?;
            if cfg!(target_os = "macos") {
                // The program is `Name.app/Contents/MacOS/program`.
                let bundle = executable.ancestors().nth(3)?;
                if bundle.extension()? != "app" {
                    return None;
                }
                Self {
                    kind: Kind::AppBundle,
                    path: bundle.to_path_buf(),
                    executable,
                }
            } else {
                Self {
                    kind: Kind::Executable,
                    path: executable.clone(),
                    executable,
                }
            }
        };
        package.can_replace().then_some(package)
    }

    /// Name of the release asset this copy updates from.
    pub(crate) fn asset_name(&self) -> &'static str {
        match self.kind {
            Kind::AppImage => "Viper-Music-x86_64.AppImage",
            Kind::Executable => "Viper-Music-x86_64.exe",
            Kind::AppBundle => "Viper-Music-macOS.zip",
        }
    }

    /// Where an update downloads to before it is checked and installed.
    pub(crate) fn download_path(&self) -> PathBuf {
        self.path.with_extension("download")
    }

    /// The program to start once the app has quit, which runs the installed update.
    pub(crate) fn executable(&self) -> &Path {
        &self.executable
    }

    /// Install the checked download at `download` over this copy.
    ///
    /// The running copy keeps its open files, so it plays on until the restart.
    ///
    /// # Errors
    ///
    /// Returns an error if the download cannot be unpacked or moved into place. This copy is left
    /// as it was.
    pub(crate) fn install(&self, download: &Path) -> anyhow::Result<()> {
        match self.kind {
            Kind::AppImage => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    fs::set_permissions(download, fs::Permissions::from_mode(0o755))?;
                }
                fs::rename(download, &self.path)
                    .with_context(|| format!("Could not replace {}", self.path.display()))
            }
            Kind::Executable => self.swap_in(download),
            Kind::AppBundle => {
                let unpacked = self.path.with_extension("update");
                let _ = fs::remove_dir_all(&unpacked);
                let result = unzip(download, &unpacked).and_then(|()| {
                    let bundle = fs::read_dir(&unpacked)?
                        .filter_map(Result::ok)
                        .map(|entry| entry.path())
                        .find(|path| path.extension().is_some_and(|extension| extension == "app"))
                        .context("The update has no app")?;
                    self.swap_in(&bundle)
                });
                let _ = fs::remove_dir_all(&unpacked);
                let _ = fs::remove_file(download);
                result
            }
        }
    }

    /// Delete what the last update moved aside, now that nothing runs from it.
    pub(crate) fn clean_up(&self) {
        let old = self.old_path();
        if old.is_dir() {
            let _ = fs::remove_dir_all(&old);
        } else if old.exists() {
            let _ = fs::remove_file(&old);
        }
    }

    /// Where the replaced copy moves while the new one takes its place.
    fn old_path(&self) -> PathBuf {
        self.path.with_extension("old")
    }

    /// Move this copy aside and `new` into its place, putting this copy back if that fails.
    fn swap_in(&self, new: &Path) -> anyhow::Result<()> {
        let old = self.old_path();
        self.clean_up();
        fs::rename(&self.path, &old)
            .with_context(|| format!("Could not move {} aside", self.path.display()))?;
        if let Err(error) = fs::rename(new, &self.path) {
            let _ = fs::rename(&old, &self.path);
            return Err(error)
                .with_context(|| format!("Could not replace {}", self.path.display()));
        }
        // A bundle's old copy can go now; a running Windows program cannot be deleted until it exits.
        if self.kind == Kind::AppBundle {
            self.clean_up();
        }
        Ok(())
    }

    /// Whether the folder holding this copy takes new files.
    fn can_replace(&self) -> bool {
        let Some(folder) = self.path.parent() else {
            return false;
        };
        let probe = folder.join(format!(".viper-update-{}", std::process::id()));
        let writable = fs::File::create(&probe).is_ok();
        let _ = fs::remove_file(&probe);
        writable
    }
}

/// Unpack the zip archive at `archive` into the folder `into`, keeping macOS file attributes.
fn unzip(archive: &Path, into: &Path) -> anyhow::Result<()> {
    let status = Command::new("ditto")
        .arg("-x")
        .arg("-k")
        .arg(archive)
        .arg(into)
        .status()
        .context("Could not unpack the update")?;
    ensure!(status.success(), "Could not unpack the update ({status})");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{Kind, Package};
    use std::fs;

    fn package(kind: Kind, path: std::path::PathBuf) -> Package {
        Package {
            kind,
            executable: path.clone(),
            path,
        }
    }

    #[test]
    fn an_executable_update_moves_the_running_copy_aside_and_cleans_it_up_later() {
        let folder = std::env::temp_dir().join(format!("viper-package-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let program = folder.join("viper.exe");
        fs::write(&program, b"old").unwrap();
        let package = package(Kind::Executable, program.clone());
        let download = package.download_path();
        fs::write(&download, b"new").unwrap();

        package.install(&download).unwrap();
        assert_eq!(fs::read(&program).unwrap(), b"new");
        assert_eq!(fs::read(folder.join("viper.old")).unwrap(), b"old");
        assert!(!download.exists());

        package.clean_up();
        assert!(!folder.join("viper.old").exists());
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn a_failed_swap_leaves_the_running_copy_in_place() {
        let folder =
            std::env::temp_dir().join(format!("viper-package-fail-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let program = folder.join("viper.exe");
        fs::write(&program, b"old").unwrap();
        let package = package(Kind::Executable, program.clone());

        assert!(package.install(&folder.join("missing.download")).is_err());
        assert_eq!(fs::read(&program).unwrap(), b"old");
        fs::remove_dir_all(&folder).unwrap();
    }
}
