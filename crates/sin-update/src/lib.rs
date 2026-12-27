//! Installs a newer version in place, for a copy of the app that the
//! Velopack installer put there. Other copies are left to whatever
//! installed them.
//!
//! Nothing is fetched until the user asks. What was fetched is installed
//! once the last window has closed, as Velopack stops every copy of the app
//! that is still running. Velopack's own library is not used: the app needs
//! little of it, and it brings some forty others.

#![forbid(unsafe_code)]

mod opening;
#[cfg_attr(not(windows), path = "no_registry.rs")]
mod registry;
mod window;

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use serde_json::Value;
use sin_cloud::checked::{self, Published};
use sin_cloud::http::{Failure, Request, Transport};
use sin_cloud::releases::{Release, is_newer};

pub use opening::{Entry, entries, folders};
pub use registry::offer_again;
pub use window::{Closed, Window};

/// What the app is called among Velopack's packages.
const ID: &str = "OriginalSin";

/// Does what the installer starts the app for, if that is what `args` ask,
/// and says whether it was; the app then ends at once.
#[must_use]
pub fn begin(args: impl IntoIterator<Item = OsString>) -> bool {
    let args: Vec<OsString> = args.into_iter().collect();
    let [asked, _version] = args.as_slice() else { return false };
    match asked.to_str() {
        Some("--veloapp-install" | "--veloapp-updated") => registry::offer(),
        Some("--veloapp-uninstall") => registry::withdraw(),
        other => return other == Some("--veloapp-obsolete"),
    }
    true
}

/// This copy of the app, which Velopack installed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    /// The folder that holds the app, its updater and its packages.
    root: PathBuf,
}

impl Installed {
    /// This copy; none if Velopack did not install it.
    #[must_use]
    pub fn find() -> Option<Self> {
        Self::of(&std::env::current_exe().ok()?)
    }

    fn of(program: &Path) -> Option<Self> {
        let current = program.parent()?;
        let copy = Self { root: current.parent()?.to_path_buf() };
        (current.join("sq.version").is_file() && copy.updater().is_file()).then_some(copy)
    }

    fn updater(&self) -> PathBuf {
        self.root.join("Update.exe")
    }

    fn packages(&self) -> PathBuf {
        self.root.join("packages")
    }

    /// Downloads what installs `release`. It is not installed yet.
    ///
    /// # Errors
    ///
    /// Fails when the release has no such version for Velopack, or it cannot
    /// be downloaded whole.
    pub fn fetch(&self, web: &dyn Transport, release: &Release) -> Result<(), Failure> {
        let files = release.page.replace("/releases/tag/", "/releases/download/");
        let list = web.fetch(&Request::get(format!("{files}/releases.win.json")))?;
        let name = package(&release.version);
        let unlisted = || Failure::Format(format!("the release does not list {name}"));
        let (bytes, sha256) = published(&list, &name).ok_or_else(unlisted)?;
        let published = Published { url: &format!("{files}/{name}"), bytes, sha256: &sha256 };
        checked::save(web, published, &self.packages().join(&name))
    }

    /// Has the newest version that was fetched installed once the app has
    /// ended, and says whether any is newer than `current`. For the very end
    /// of the app.
    ///
    /// # Errors
    ///
    /// Fails when the updater cannot be started.
    pub fn install_after(&self, current: &str) -> io::Result<bool> {
        let Some(package) = self.fetched(current) else { return Ok(false) };
        let own = std::process::id().to_string();
        let mut updater = Command::new(self.updater());
        updater.args(["apply", "--silent", "--norestart", "--waitPid", &own, "--package"]);
        updater.arg(package).current_dir(&self.root).spawn().map(|_| true)
    }

    /// The package of the newest version that was fetched and is newer than
    /// `current`.
    fn fetched(&self, current: &str) -> Option<PathBuf> {
        let files = std::fs::read_dir(self.packages()).ok()?.filter_map(Result::ok);
        let versions = files.filter_map(|file| {
            Some((version_of(&file.file_name().to_string_lossy())?.to_owned(), file.path()))
        });
        let newer = versions.filter(|(version, _)| is_newer(version, current));
        let newest =
            newer.reduce(|one, other| if is_newer(&other.0, &one.0) { other } else { one });
        newest.map(|(_, package)| package)
    }
}

/// Ends this `window`, and has a newer version than `current` that was
/// fetched installed; says whether it is. Not while another window is open,
/// which the installer would stop.
#[must_use]
pub fn finish(window: Option<Window>, app: Option<&Installed>, current: &str) -> bool {
    let closed = window.and_then(Window::close);
    let app = app.filter(|_| closed.is_some());
    app.is_some_and(|app| app.install_after(current).unwrap_or(false))
}

/// What the package of this whole version is called.
fn package(version: &str) -> String {
    format!("{ID}-{version}-full.nupkg")
}

fn version_of(package: &str) -> Option<&str> {
    package.strip_prefix(ID)?.strip_prefix('-')?.strip_suffix("-full.nupkg")
}

/// The size and SHA-256 that Velopack's list of a release gives for the
/// package called `name`.
fn published(list: &[u8], name: &str) -> Option<(u64, String)> {
    let list: Value = serde_json::from_slice(list).ok()?;
    let is_it = |asset: &&Value| asset.get("FileName").and_then(Value::as_str) == Some(name);
    let asset = list.get("Assets")?.as_array()?.iter().find(is_it)?;
    let sum = asset.get("SHA256")?.as_str()?.to_lowercase();
    Some((asset.get("Size")?.as_u64()?, sum))
}

#[cfg(test)]
mod tests;
