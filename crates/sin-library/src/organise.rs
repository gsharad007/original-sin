//! Moving, renaming and binning photos, each with its sidecars.
//!
//! Nothing is ever overwritten: when a photo's new place, or its sidecar's,
//! is taken, the photo stays where it was. Deleting goes only through the
//! system's trash, where it can be put back. A sidecar named for the stem
//! (`IMG_1.xmp`) that another file shares, as a raw and a JPEG of one shot
//! do, is copied rather than moved, and left behind when the photo is binned.
//! The sidecars of a photo's virtual copies (`IMG_1.JPG.copy2.xmp`) go
//! wherever it goes, and a copy alone is binned by binning its sidecar.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use sin_imaging::files::create_new;

/// What to do to some photos of the library. Paths are relative to it, or
/// full paths inside a folder added to it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Job {
    /// Each photo to a new path: another folder, a new name, or both.
    Relocate(Vec<(PathBuf, PathBuf)>),
    /// Each photo to the system's trash.
    Trash(Vec<PathBuf>),
    /// Virtual copies of each photo, by number, to the system's trash: only
    /// their sidecars, as the photo stays.
    Forget(Vec<(PathBuf, Vec<u16>)>),
}

/// How one photo fared, by its path before the job.
pub type Outcome = (PathBuf, Result<(), String>);

/// Where binned files go; [`system_trash`] in the app.
pub type Bin<'a> = &'a dyn Fn(&[PathBuf]) -> Result<(), String>;

/// The Recycle Bin on Windows, the freedesktop trash on Linux. With
/// nothing to bin it does nothing, as the Recycle Bin fails on an empty list.
///
/// # Errors
///
/// Fails with the system's reason when a file cannot be moved to the bin.
pub fn system_trash(files: &[PathBuf]) -> Result<(), String> {
    if files.is_empty() {
        return Ok(());
    }
    trash::delete_all(files).map_err(|error| error.to_string())
}

/// Does the job photo by photo; one that fails is left as it was.
pub fn carry_out(root: &Path, job: &Job, bin: Bin<'_>) -> Vec<Outcome> {
    let places = Places { root, others: &crate::folders::load(root) };
    match job {
        Job::Relocate(moves) => {
            moves.iter().map(|(from, to)| (from.clone(), relocate(places, from, to))).collect()
        }
        Job::Trash(photos) => {
            photos.iter().map(|photo| (photo.clone(), throw_away(places, photo, bin))).collect()
        }
        Job::Forget(copies) => copies
            .iter()
            .map(|(photo, numbers)| (photo.clone(), forget(places, photo, numbers, bin)))
            .collect(),
    }
}

/// The library's own folder and those added to it.
#[derive(Clone, Copy)]
struct Places<'a> {
    root: &'a Path,
    others: &'a [PathBuf],
}

impl Places<'_> {
    /// Refuses a path outside the library: neither plain inside its own
    /// folder nor inside one added to it.
    fn inside(self, path: &Path) -> Result<(), String> {
        let plain = path.components().all(|part| matches!(part, Component::Normal(_)));
        if (plain && path.file_name().is_some()) || crate::folders::within(self.others, path) {
            Ok(())
        } else {
            Err(format!("{} is not a place in the library", path.display()))
        }
    }
}

fn relocate(places: Places<'_>, from: &Path, to: &Path) -> Result<(), String> {
    places.inside(from)?;
    places.inside(to)?;
    let root = places.root;
    let (source, target) = (root.join(from), root.join(to));
    if !source.is_file() {
        return Err(format!("{} is gone", from.display()));
    }
    let carried = beside(&source).map_err(|e| e.to_string())?.carried(&source, &target);
    let destinations = std::iter::once(&target).chain(carried.iter().map(|c| &c.to));
    if let Some(taken) = destinations.into_iter().find(|path| path.exists()) {
        return Err(format!("{} is already there", shown(root, taken)));
    }
    if let Some(folder) = target.parent() {
        fs::create_dir_all(folder).map_err(|e| e.to_string())?;
    }
    move_new(&source, &target).map_err(|e| format!("{}: {e}", from.display()))?;
    carry(&carried).inspect_err(|_| drop(move_new(&target, &source)))
}

/// Moves or copies each sidecar; on a failure, puts back those already moved.
/// Puts back the sidecars already carried, as far as it can.
fn undo(carried: &[Carried]) {
    for back in carried {
        drop(if back.copy { fs::remove_file(&back.to) } else { move_new(&back.to, &back.from) });
    }
}

fn carry(carried: &[Carried]) -> Result<(), String> {
    for (done, sidecar) in carried.iter().enumerate() {
        let result =
            if sidecar.copy { copy_new(&sidecar.from, &sidecar.to) } else { sidecar.shift() };
        if let Err(error) = result {
            undo(carried.get(..done).unwrap_or_default());
            return Err(format!("{}: {error}", sidecar.from.display()));
        }
    }
    Ok(())
}

fn throw_away(places: Places<'_>, photo: &Path, bin: Bin<'_>) -> Result<(), String> {
    places.inside(photo)?;
    let root = places.root;
    let source = root.join(photo);
    if !source.is_file() {
        return Err(format!("{} is gone", photo.display()));
    }
    let beside = beside(&source).map_err(|e| e.to_string())?;
    let folder = source.parent().unwrap_or(root);
    let own = beside.sidecars.iter().filter(|s| !(s.stem && beside.shared));
    let mut files = vec![source.clone()];
    files.extend(own.map(|sidecar| folder.join(&sidecar.name)));
    bin(&files)
}

/// Bins the sidecars of a photo's virtual copies; one never written, or
/// gone already, needs nothing.
fn forget(places: Places<'_>, photo: &Path, copies: &[u16], bin: Bin<'_>) -> Result<(), String> {
    places.inside(photo)?;
    let sidecars =
        copies.iter().map(|&copy| crate::sidecar::copy_sidecar(places.root, photo, copy));
    bin(&sidecars.filter(|sidecar| sidecar.is_file()).collect::<Vec<_>>())
}

/// A path that stays in the library: no root, no `..`, and a name.
fn shown(root: &Path, path: &Path) -> String {
    path.strip_prefix(root).unwrap_or(path).display().to_string()
}

/// A sidecar found beside a photo, by its exact name.
struct Sidecar {
    name: OsString,
    /// Named for the photo's stem (`IMG_1.xmp`) rather than its whole name.
    stem: bool,
    /// What follows the photo's name or stem and a dot: `xmp` or `XMP` as
    /// found, or `copy2.xmp` for a virtual copy's.
    ending: String,
}

/// The photo's sidecars, and whether another file shares its stem.
struct Beside {
    sidecars: Vec<Sidecar>,
    shared: bool,
}

struct Carried {
    from: PathBuf,
    to: PathBuf,
    copy: bool,
}

impl Carried {
    fn shift(&self) -> io::Result<()> {
        move_new(&self.from, &self.to)
    }
}

/// Reads the photo's folder for its sidecars, comparing names exactly, so a
/// folder that ignores case does not count one file twice.
fn beside(photo: &Path) -> io::Result<Beside> {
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
    fn carried(&self, source: &Path, target: &Path) -> Vec<Carried> {
        let here = source.parent().unwrap_or_else(|| Path::new(""));
        let there = target.parent().unwrap_or_else(|| Path::new(""));
        let sidecar = |sidecar: &Sidecar| {
            let base = if sidecar.stem { target.file_stem() } else { target.file_name() };
            Carried {
                from: here.join(&sidecar.name),
                to: there.join(dotted(base.unwrap_or_default(), &sidecar.ending)),
                copy: sidecar.stem && self.shared,
            }
        };
        self.sidecars.iter().map(sidecar).collect()
    }
}

/// Moves a file to a path that must not exist yet. A hard link fails
/// rather than replace; where links are not possible, the path is checked
/// first.
fn move_new(from: &Path, to: &Path) -> io::Result<()> {
    match fs::hard_link(from, to) {
        Ok(()) => fs::remove_file(from).inspect_err(|_| drop(fs::remove_file(to))),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Err(error),
        Err(_) if to.exists() => Err(io::ErrorKind::AlreadyExists.into()),
        Err(_) => fs::rename(from, to),
    }
}

fn copy_new(from: &Path, to: &Path) -> io::Result<()> {
    create_new(to, &fs::read(from)?)
}

mod moved;
pub use moved::remember;

#[cfg(test)]
pub(crate) mod tests {
    use std::cell::RefCell;

    use super::*;

    pub(super) fn library(files: &[&str]) -> tempfile::TempDir {
        let root = tempfile::tempdir().expect("temp");
        for file in files {
            let path = root.path().join(file);
            fs::create_dir_all(path.parent().expect("folder")).expect("folder");
            fs::write(path, file.as_bytes()).expect("file");
        }
        root
    }

    fn there(root: &tempfile::TempDir, file: &str) -> bool {
        root.path().join(file).is_file()
    }

    fn relocation(root: &tempfile::TempDir, from: &str, to: &str) -> Result<(), String> {
        let job = Job::Relocate(vec![(from.into(), to.into())]);
        let outcomes = carry_out(root.path(), &job, &|_| Ok(()));
        assert_eq!(outcomes.len(), 1);
        outcomes.into_iter().try_for_each(|(_, outcome)| outcome)
    }

    #[test]
    fn a_moved_photo_takes_its_sidecar_into_a_new_folder() {
        let root = library(&["a.jpg", "a.jpg.xmp", "b.jpg"]);
        assert_eq!(relocation(&root, "a.jpg", "2024/trip/a.jpg"), Ok(()));
        assert!(there(&root, "2024/trip/a.jpg") && there(&root, "2024/trip/a.jpg.xmp"));
        assert!(!there(&root, "a.jpg") && !there(&root, "a.jpg.xmp"));
        let moved = fs::read_to_string(root.path().join("2024/trip/a.jpg.xmp")).expect("read");
        assert_eq!(moved, "a.jpg.xmp", "the same sidecar");
        assert!(there(&root, "b.jpg"));
    }

    #[test]
    fn a_renamed_photo_renames_its_sidecars_in_their_own_style() {
        let root = library(&["IMG_1.JPG", "IMG_1.JPG.XMP", "IMG_2.cr2", "IMG_2.xmp"]);
        assert_eq!(relocation(&root, "IMG_1.JPG", "beach.JPG"), Ok(()));
        assert!(there(&root, "beach.JPG") && there(&root, "beach.JPG.XMP"));
        assert_eq!(relocation(&root, "IMG_2.cr2", "dunes.cr2"), Ok(()));
        assert!(there(&root, "dunes.cr2") && there(&root, "dunes.xmp"));
        assert!(!there(&root, "IMG_2.xmp"));
    }

    #[test]
    fn a_sidecar_shared_by_a_raw_and_its_jpeg_is_copied_and_kept() {
        let root = library(&["IMG_3.CR2", "IMG_3.JPG", "IMG_3.xmp"]);
        let binned = RefCell::new(Vec::new());
        let bin = |files: &[PathBuf]| {
            binned.borrow_mut().extend_from_slice(files);
            Ok(())
        };
        let job = Job::Trash(vec!["IMG_3.CR2".into()]);
        assert_eq!(carry_out(root.path(), &job, &bin)[0].1, Ok(()));
        assert_eq!(*binned.borrow(), [root.path().join("IMG_3.CR2")], "the JPEG still needs it");
        assert_eq!(relocation(&root, "IMG_3.JPG", "best/IMG_3.JPG"), Ok(()));
        assert!(there(&root, "best/IMG_3.xmp") && there(&root, "IMG_3.xmp"));
    }

    #[test]
    fn nothing_is_overwritten_and_nothing_moves_when_a_place_is_taken() {
        let root = library(&["a.jpg", "a.jpg.xmp", "b.jpg", "c.jpg.xmp"]);
        let taken = relocation(&root, "a.jpg", "b.jpg");
        assert!(taken.is_err_and(|why| why.contains("b.jpg is already there")));
        let sidecar = relocation(&root, "a.jpg", "c.jpg");
        assert!(sidecar.is_err_and(|why| why.contains("c.jpg.xmp")));
        assert!(there(&root, "a.jpg") && there(&root, "a.jpg.xmp") && !there(&root, "c.jpg"));
        assert_eq!(fs::read_to_string(root.path().join("b.jpg")).expect("read"), "b.jpg");
    }

    #[test]
    fn missing_photos_and_paths_outside_the_library_are_refused() {
        let root = library(&["a.jpg"]);
        assert!(relocation(&root, "gone.jpg", "x.jpg").is_err_and(|why| why.contains("gone")));
        for outside in ["../a.jpg", "/tmp/a.jpg", "sub/.."] {
            assert!(relocation(&root, "a.jpg", outside).is_err(), "{outside}");
        }
        assert!(there(&root, "a.jpg"));
        let job = Job::Trash(vec!["gone.jpg".into(), "../a.jpg".into()]);
        assert!(carry_out(root.path(), &job, &|_| Ok(())).iter().all(|(_, o)| o.is_err()));
    }

    #[test]
    fn photos_in_added_folders_move_and_bin_like_the_rest() {
        let (root, other) = (library(&["a.jpg"]), library(&["2019/old.jpg", "2019/old.jpg.xmp"]));
        crate::folders::add(root.path(), other.path()).expect("added");
        let old = other.path().join("2019/old.jpg");
        let to = other.path().join("best/old.jpg");
        let job = Job::Relocate(vec![(old, to.clone()), ("a.jpg".into(), "b.jpg".into())]);
        let outcomes = carry_out(root.path(), &job, &|_| Ok(()));
        assert!(outcomes.iter().all(|(_, outcome)| outcome.is_ok()), "{outcomes:?}");
        assert!(to.is_file() && other.path().join("best/old.jpg.xmp").is_file());
        let into_library = Job::Relocate(vec![(to, "kept/old.jpg".into())]);
        assert_eq!(carry_out(root.path(), &into_library, &|_| Ok(()))[0].1, Ok(()));
        assert!(there(&root, "kept/old.jpg") && there(&root, "kept/old.jpg.xmp"));
        let stranger = tempfile::tempdir().expect("elsewhere").path().join("x.jpg");
        let refused = Job::Trash(vec![stranger, other.path().join("../x.jpg")]);
        let outcomes = carry_out(root.path(), &refused, &|_| Ok(()));
        assert!(
            outcomes.iter().all(|(_, o)| o.as_ref().is_err_and(|why| why.contains("not a place")))
        );
    }

    #[test]
    fn binning_hands_the_photo_and_its_sidecars_to_the_trash() {
        let root = library(&["a.jpg", "a.jpg.xmp", "a.xmp", "b.jpg"]);
        let binned = RefCell::new(Vec::new());
        let bin = |files: &[PathBuf]| {
            binned.borrow_mut().push(files.len());
            if files.len() > 1 { Ok(()) } else { Err("the trash is full".to_owned()) }
        };
        let job = Job::Trash(vec!["a.jpg".into(), "b.jpg".into()]);
        let outcomes = carry_out(root.path(), &job, &bin);
        assert_eq!(outcomes[0].1, Ok(()));
        assert_eq!(outcomes[1].1, Err("the trash is full".to_owned()));
        assert_eq!(*binned.borrow(), [3, 1]);
    }

    #[test]
    fn virtual_copies_go_with_their_photo() {
        let root = library(&["a.jpg", "a.jpg.copy1.xmp", "a.jpg.copy12.xmp", "a.jpg.copy.xmp"]);
        assert_eq!(relocation(&root, "a.jpg", "trip/b.jpg"), Ok(()));
        assert!(there(&root, "trip/b.jpg.copy1.xmp") && there(&root, "trip/b.jpg.copy12.xmp"));
        assert!(there(&root, "a.jpg.copy.xmp"), "not a copy's sidecar");
    }

    #[test]
    fn virtual_copies_are_binned_alone_or_with_their_photo() {
        let root = library(&["trip/b.jpg", "trip/b.jpg.copy1.xmp", "trip/b.jpg.copy12.xmp"]);
        let binned = RefCell::new(Vec::new());
        let bin = |files: &[PathBuf]| {
            binned
                .borrow_mut()
                .extend(files.iter().map(|f| f.strip_prefix(root.path()).map(Path::to_path_buf)));
            Ok(())
        };
        let job =
            Job::Forget(vec![("trip/b.jpg".into(), vec![12, 7]), ("../b.jpg".into(), vec![1])]);
        let outcomes = carry_out(root.path(), &job, &bin);
        assert_eq!(outcomes[0], ("trip/b.jpg".into(), Ok(())));
        assert!(outcomes[1].1.is_err(), "outside the library");
        assert_eq!(*binned.borrow(), [Ok(PathBuf::from("trip/b.jpg.copy12.xmp"))]);
        binned.borrow_mut().clear();
        let photo = Job::Trash(vec!["trip/b.jpg".into()]);
        assert_eq!(carry_out(root.path(), &photo, &bin)[0].1, Ok(()));
        assert_eq!(binned.borrow().len(), 3, "the photo and both copies' sidecars");
    }

    #[test]
    fn moving_onto_an_existing_file_fails_without_harm() {
        let root = library(&["a.jpg", "b.jpg"]);
        let (a, b) = (root.path().join("a.jpg"), root.path().join("b.jpg"));
        assert_eq!(move_new(&a, &b).map_err(|e| e.kind()), Err(io::ErrorKind::AlreadyExists));
        assert!(a.is_file() && b.is_file());
        assert!(copy_new(&a, &b).is_err());
    }

    #[test]
    fn a_sidecar_that_cannot_follow_puts_everything_back() {
        let root = library(&["a.jpg", "a.cr2"]);
        fs::create_dir(root.path().join("a.xmp")).expect("a folder where a sidecar would be");
        let failed = relocation(&root, "a.jpg", "trip/a.jpg");
        assert!(failed.is_err_and(|why| why.contains("a.xmp")));
        assert!(there(&root, "a.jpg") && !there(&root, "trip/a.jpg"));
    }

    #[test]
    fn sidecars_already_carried_go_back_when_a_later_one_fails() {
        let root = library(&["a.jpg.xmp", "a.xmp"]);
        let at = |name: &str| root.path().join(name);
        let carried = [
            Carried { from: at("a.jpg.xmp"), to: at("b.jpg.xmp"), copy: false },
            Carried { from: at("a.xmp"), to: at("b.xmp"), copy: true },
            Carried { from: at("gone.xmp"), to: at("c.xmp"), copy: true },
        ];
        assert!(carry(&carried).is_err_and(|why| why.contains("gone.xmp")));
        assert!(there(&root, "a.jpg.xmp") && there(&root, "a.xmp"));
        assert!(!there(&root, "b.jpg.xmp") && !there(&root, "b.xmp"));
    }

    #[test]
    fn what_cannot_be_linked_is_renamed_but_never_over_a_file() {
        let root = library(&["taken.jpg"]);
        let folder = root.path().join("folder");
        fs::create_dir(&folder).expect("folder");
        let taken = move_new(&folder, &root.path().join("taken.jpg"));
        assert_eq!(taken.map_err(|e| e.kind()), Err(io::ErrorKind::AlreadyExists));
        assert!(move_new(&folder, &root.path().join("moved")).is_ok());
        assert!(root.path().join("moved").is_dir());
    }

    #[test]
    fn an_empty_trash_job_touches_nothing() {
        assert_eq!(system_trash(&[]), Ok(()));
    }
}
