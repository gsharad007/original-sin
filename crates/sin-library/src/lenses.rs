//! Lens profiles from the copy of lensfun's database another program
//! installed.
//!
//! That is darktable or `RawTherapee` on Windows, the system's packages
//! on Linux. They are read once, on first use, on the worker that asked;
//! the database is not shipped with the app (ADR 0055).

use std::env;
use std::ffi::OsString;
use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use exif::{Exif, In, Tag, Value};
use sin_catalog::lenses::{Found, Lenses, Shot};

/// Folders named here, apart by the system's path separator, are read in
/// place of those found, so another copy of the database can be used.
pub const FOLDERS_VARIABLE: &str = "SIN_LENSFUN";

/// The lenses of the database found, read once.
pub fn installed() -> &'static Lenses {
    static LENSES: OnceLock<Lenses> = OnceLock::new();
    LENSES.get_or_init(|| read(&folders()))
}

/// The lenses of the database files in `folders`.
#[must_use]
pub fn read(folders: &[PathBuf]) -> Lenses {
    let mut lenses = Lenses::default();
    for folder in folders {
        let Ok(listed) = fs::read_dir(folder) else { continue };
        let mut files: Vec<PathBuf> = listed.flatten().map(|entry| entry.path()).collect();
        files.retain(|file| file.extension().is_some_and(|e| e.eq_ignore_ascii_case("xml")));
        files.sort();
        for file in files {
            if let Ok(text) = fs::read_to_string(&file) {
                drop(lenses.add(&text));
            }
        }
    }
    lenses
}

/// The folders read, as lensfun reads them: the newest whole copy of the
/// database, then the user's own additions. Those named in
/// [`FOLDERS_VARIABLE`] are read instead, when it is set.
pub fn folders() -> Vec<PathBuf> {
    if let Some(named) = env::var_os(FOLDERS_VARIABLE) {
        return env::split_paths(&named).collect();
    }
    let (copies, own) = if cfg!(windows) {
        windows_folders(env::var_os("ProgramFiles"), env::var_os("LOCALAPPDATA"))
    } else {
        let data = env::var_os("XDG_DATA_HOME").map(PathBuf::from);
        let home = || env::var_os("HOME").map(|home| Path::new(&home).join(".local/share"));
        unix_folders(data.or_else(home).as_deref())
    };
    newest(&copies).into_iter().chain(own).collect()
}

/// The copy whose `timestamp.txt` is latest, a copy without one counting
/// as older than any with one; on a tie, the later in the list, since
/// updates come after what they update. Empty or missing folders are not
/// copies at all.
fn newest(copies: &[PathBuf]) -> Option<PathBuf> {
    let stamped = copies.iter().filter_map(|copy| {
        fs::read_dir(copy).ok()?.next()?.ok()?;
        let stamp = fs::read_to_string(copy.join("timestamp.txt")).ok();
        Some((stamp.and_then(|text| text.trim().parse::<i64>().ok()).unwrap_or(0), copy))
    });
    stamped.max_by_key(|(stamp, _)| *stamp).map(|(_, copy)| copy.clone())
}

/// The whole copies of the database on Linux and other Unix systems: the
/// system's, its updates, and the user's updates; then the user's own
/// folder.
fn unix_folders(data: Option<&Path>) -> (Vec<PathBuf>, Option<PathBuf>) {
    let system = ["/usr/share/lensfun", "/usr/local/share/lensfun", "/var/lib/lensfun-updates"];
    let mut copies: Vec<PathBuf> = system.iter().map(|f| Path::new(f).join("version_1")).collect();
    copies.extend(data.map(|data| data.join("lensfun/updates/version_1")));
    (copies, data.map(|data| data.join("lensfun")))
}

/// The whole copies on Windows: darktable's, each `RawTherapee`
/// version's, and lensfun's updates in the user's folder; then the
/// user's own folder.
fn windows_folders(
    programs: Option<OsString>,
    local: Option<OsString>,
) -> (Vec<PathBuf>, Option<PathBuf>) {
    let mut copies = Vec::new();
    if let Some(programs) = programs.map(PathBuf::from) {
        copies.push(programs.join("darktable/share/lensfun/version_1"));
        let versions = fs::read_dir(programs.join("RawTherapee")).into_iter().flatten().flatten();
        let mut versions: Vec<PathBuf> = versions.map(|entry| entry.path()).collect();
        versions.sort();
        copies.extend(versions.into_iter().map(|version| version.join("share/lensfun")));
    }
    let local = local.map(PathBuf::from);
    copies.extend(local.as_ref().map(|local| local.join("lensfun/updates/version_1")));
    (copies, local.map(|local| local.join("lensfun")))
}

/// The profile of the lens that took the photo at `relative`, worked out
/// for it, or why there is none.
///
/// # Errors
///
/// Fails with the reason when no profile matches the photo's camera and lens.
pub fn profile_for(root: &Path, relative: &Path, lenses: &Lenses) -> Result<Found, String> {
    if lenses.is_empty() {
        return Err(
            "No lens profiles are installed. darktable, RawTherapee or lensfun bring them."
                .to_owned(),
        );
    }
    let shot = shot(root, relative).ok_or("The photo does not say which camera took it.")?;
    lenses.find(&shot).ok_or_else(|| {
        let lens = if shot.lens_model.is_empty() { &shot.camera_model } else { &shot.lens_model };
        format!("No profile was found for the {lens}.")
    })
}

/// What the photo's details say of the camera and lens that took it.
#[must_use]
pub fn shot(root: &Path, relative: &Path) -> Option<Shot> {
    let bytes = fs::read(root.join(relative)).ok()?;
    let exif = exif::Reader::new().read_from_container(&mut Cursor::new(bytes)).ok()?;
    let text = |tag| text(&exif, tag);
    let focal = number(&exif, Tag::FocalLength).unwrap_or(0.0);
    let full_frame = number(&exif, Tag::FocalLengthIn35mmFilm);
    let shot = Shot {
        camera_maker: text(Tag::Make),
        camera_model: text(Tag::Model),
        lens_maker: text(Tag::LensMake),
        lens_model: text(Tag::LensModel),
        focal,
        aperture: number(&exif, Tag::FNumber).filter(|f| *f > 0.0),
        distance: number(&exif, Tag::SubjectDistance).filter(|d| *d > 0.0),
        crop: full_frame.filter(|_| focal > 0.0).map(|full| full / focal).filter(|c| *c > 0.0),
    };
    (!shot.camera_model.is_empty()).then_some(shot)
}

fn text(exif: &Exif, tag: Tag) -> String {
    let Some(field) = exif.get_field(tag, In::PRIMARY) else { return String::new() };
    match &field.value {
        Value::Ascii(parts) => {
            parts.first().map(|part| String::from_utf8_lossy(part).trim().to_owned())
        }
        _ => None,
    }
    .unwrap_or_default()
}

fn number(exif: &Exif, tag: Tag) -> Option<f64> {
    let field = exif.get_field(tag, In::PRIMARY)?;
    match &field.value {
        Value::Rational(values) => values.first().map(exif::Rational::to_f64),
        Value::Short(values) => values.first().map(|v| f64::from(*v)),
        _ => None,
    }
    .filter(|value| value.is_finite())
}

#[cfg(test)]
mod tests;
