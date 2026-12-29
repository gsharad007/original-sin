//! The sidecars beside a photo, and how each follows it to a new place.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::{copy_new, move_new};

/// A sidecar found beside a photo, by its exact name.
pub(super) struct Sidecar {
    pub(super) name: OsString,
    /// Named for the photo's stem (`IMG_1.xmp`) rather than its whole name.
    pub(super) stem: bool,
    /// What follows the photo's name or stem and a dot: `xmp` or `XMP` as
    /// found, or `copy2.xmp` for a virtual copy's.
    ending: String,
}

/// The photo's sidecars, and whether another file shares its stem.
pub(super) struct Beside {
    pub(super) sidecars: Vec<Sidecar>,
    pub(super) shared: bool,
}

pub(super) struct Carried {
    pub(super) from: PathBuf,
    pub(super) to: PathBuf,
    pub(super) way: Way,
}

/// How a sidecar follows its photo.
#[derive(Clone, Copy)]
pub(super) enum Way {
    Move,
    /// Another file still needs it where it is.
    Copy,
    /// The other file that shared it took a copy there before.
    Leave,
    /// It is where it should be already.
    Stay,
}

impl Way {
    pub(super) const fn is_new(self) -> bool {
        matches!(self, Self::Move | Self::Copy)
    }
}

impl Carried {
    fn new((from, to): (PathBuf, PathBuf), shared: bool, by_stem: bool) -> Self {
        let needed = from == to || (shared && by_stem);
        let way = match (needed, from == to || (by_stem && is_same(&from, &to))) {
            (true, true) => Way::Stay,
            (true, false) => Way::Copy,
            (false, true) => Way::Leave,
            (false, false) => Way::Move,
        };
        Self { from, to, way }
    }

    pub(super) fn bring(&self) -> io::Result<()> {
        match self.way {
            Way::Move => move_new(&self.from, &self.to),
            Way::Copy => copy_new(&self.from, &self.to),
            Way::Leave => fs::remove_file(&self.from),
            Way::Stay => Ok(()),
        }
    }

    pub(super) fn bring_back(&self) -> io::Result<()> {
        match self.way {
            Way::Move => move_new(&self.to, &self.from),
            Way::Copy => fs::remove_file(&self.to),
            Way::Leave => copy_new(&self.to, &self.from),
            Way::Stay => Ok(()),
        }
    }
}

/// Whether both files are there and hold the same bytes.
fn is_same(one: &Path, other: &Path) -> bool {
    other.is_file() && fs::read(one).is_ok_and(|one| fs::read(other).ok() == Some(one))
}

/// Reads the photo's folder for its sidecars, comparing names exactly, so a
/// folder that ignores case does not count one file twice.
pub(super) fn beside(photo: &Path) -> io::Result<Beside> {
    let folder = photo.parent().unwrap_or_else(|| Path::new("."));
    let name = photo.file_name().unwrap_or_default();
    let stem = photo.file_stem().unwrap_or_default();
    let mut found = Beside { sidecars: Vec::new(), shared: false };
    for entry in fs::read_dir(folder)? {
        let other = entry?.file_name();
        match sidecar_named(&other, name, stem) {
            Some(sidecar) => found.sidecars.push(sidecar),
            None => found.shared |= other != name && Path::new(&other).file_stem() == Some(stem),
        }
    }
    Ok(found)
}

/// The file as a sidecar of the photo `name`, if it is one: its own, or
/// one of its virtual copies'.
fn sidecar_named(other: &OsStr, name: &OsStr, stem: &OsStr) -> Option<Sidecar> {
    let copy = crate::sidecar::copy_named(other).filter(|(photo, _)| OsStr::new(photo) == name);
    if let Some((_, copy)) = copy {
        let ending = format!("copy{copy}.xmp");
        return Some(Sidecar { name: other.to_os_string(), stem: false, ending });
    }
    ["xmp", "XMP"].into_iter().find_map(|extension| {
        let stem_style = if other == dotted(name, extension) {
            false
        } else if other == dotted(stem, extension) {
            true
        } else {
            return None;
        };
        Some(Sidecar { name: other.to_os_string(), stem: stem_style, ending: extension.into() })
    })
}

fn dotted(base: &OsStr, extension: &str) -> OsString {
    let mut full = base.to_os_string();
    full.push(".");
    full.push(extension);
    full
}

impl Beside {
    /// Where each sidecar of the photo at `source` goes when the photo goes
    /// to `target`.
    pub(super) fn carried(&self, source: &Path, target: &Path) -> Vec<Carried> {
        let here = source.parent().unwrap_or_else(|| Path::new(""));
        let there = target.parent().unwrap_or_else(|| Path::new(""));
        let sidecar = |sidecar: &Sidecar| {
            let base = if sidecar.stem { target.file_stem() } else { target.file_name() };
            let to = there.join(dotted(base.unwrap_or_default(), &sidecar.ending));
            Carried::new((here.join(&sidecar.name), to), self.shared, sidecar.stem)
        };
        self.sidecars.iter().map(sidecar).collect()
    }
}

/// Puts back the sidecars already carried, as far as it can.
fn undo(carried: &[Carried]) {
    for back in carried {
        drop(back.bring_back());
    }
}

/// Has each sidecar follow; on a failure, puts back those already moved.
pub(super) fn carry(carried: &[Carried]) -> Result<(), String> {
    for (done, sidecar) in carried.iter().enumerate() {
        if let Err(error) = sidecar.bring() {
            undo(carried.get(..done).unwrap_or_default());
            return Err(format!("{}: {error}", sidecar.from.display()));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
