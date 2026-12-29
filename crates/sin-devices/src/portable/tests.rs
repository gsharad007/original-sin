use std::cell::RefCell;

use super::*;

/// A pretend device whose DCIM folder is a folder on disk.
#[derive(Default)]
struct Fake {
    phone: PathBuf,
    /// A file it says it could not copy.
    refuse: Option<&'static str>,
    /// Says it copied files it did not.
    lie: bool,
    /// Fails after copying this many.
    break_after: Option<usize>,
}

impl Fake {
    fn find(heard: &mut dyn FnMut(&str) -> bool) {
        let lines =
            ["Pixel 8\tInternal shared storage\tDCIM", "Canon\tSD\tDCIM", "Canon\tCF\tDCIM", "x"];
        for line in lines {
            heard(line);
        }
    }

    fn list(&self, heard: &mut dyn FnMut(&str) -> bool) {
        for entry in walkdir::WalkDir::new(&self.phone).sort_by_file_name().into_iter().flatten() {
            if entry.file_type().is_file() {
                let relative = entry.path().strip_prefix(&self.phone).expect("inside");
                let size = entry.metadata().expect("size").len();
                heard(&format!("{size}\t{}", relative.to_string_lossy().replace('\\', "/")));
            }
        }
    }

    fn copy(
        &self,
        mut lines: std::str::Lines<'_>,
        heard: &mut dyn FnMut(&str) -> bool,
    ) -> Result<(), String> {
        let into = PathBuf::from(lines.next().expect("destination"));
        for (n, line) in lines.enumerate() {
            let (_, relative) = line.split_once('\t').expect("size and path");
            if self.break_after == Some(n) {
                return Err("The device went away.".into());
            }
            if !heard(&self.copy_one(relative, &into)) {
                break;
            }
        }
        Ok(())
    }

    fn copy_one(&self, relative: &str, into: &Path) -> String {
        if self.refuse == Some(relative) {
            return format!("no\t{relative}\tIt is locked.");
        }
        let target = into.join(relative);
        fs::create_dir_all(target.parent().expect("folder")).expect("mkdir");
        if !self.lie {
            fs::copy(self.phone.join(relative), target).expect("copy");
        }
        format!("ok\t{relative}")
    }
}

impl Shell for Fake {
    fn run(
        &self,
        script: Script,
        input: &str,
        heard: &mut dyn FnMut(&str) -> bool,
    ) -> Result<(), String> {
        let mut lines = input.lines();
        let (root, route) = (lines.next(), lines.next());
        assert!(root.is_some() && route.is_some(), "every script is told where to go");
        match script {
            Script::Find => Self::find(heard),
            Script::List => self.list(heard),
            Script::Copy => return self.copy(lines, heard),
        }
        Ok(())
    }
}

struct Broken;

impl Shell for Broken {
    fn run(&self, _: Script, _: &str, _: &mut dyn FnMut(&str) -> bool) -> Result<(), String> {
        Err("PowerShell is missing.".into())
    }
}

fn phone_with(files: &[(&str, &str)]) -> tempfile::TempDir {
    let phone = tempfile::tempdir().expect("temp");
    for (relative, text) in files {
        let path = phone.path().join(relative);
        fs::create_dir_all(path.parent().expect("folder")).expect("mkdir");
        fs::write(path, text).expect("write");
    }
    phone
}

fn pixel() -> Portable {
    Portable::new(None, ["Pixel 8", "Internal shared storage", "DCIM"].map(String::from).to_vec())
}

fn staged(shell: &dyn Shell, into: &Path) -> Staged {
    stage(shell, &pixel(), into, &Cancel::default(), &|_, _| {}).expect("staged")
}

#[test]
fn devices_are_named_and_a_device_with_two_cards_shows_both() {
    let found = find(&Fake::default(), None);
    let names: Vec<&str> = found.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["Pixel 8", "Canon \u{2013} SD", "Canon \u{2013} CF"]);
    assert_eq!(found[0].1, pixel());
    assert_eq!(pixel().shown(), "Pixel 8 \u{203a} Internal shared storage \u{203a} DCIM");
    assert_eq!(pixel().storage(), &pixel().route[..pixel().route.len() - 1]);
    assert_eq!(Portable::new(None, Vec::new()).storage().len(), 0);
    assert_eq!(find(&Broken, None), Vec::<(String, Portable)>::new());
}

#[test]
fn new_photos_are_copied_once_and_remembered_after_import() {
    let phone = phone_with(&[("Camera/a.jpg", "aaa"), ("Camera/b.jpg", "bb")]);
    let fake = Fake { phone: phone.path().into(), ..Fake::default() };
    let cache = tempfile::tempdir().expect("temp");
    let into = cache.path().join("Pixel 8");
    let heard = RefCell::new(Vec::new());
    let first = stage(&fake, &pixel(), &into, &Cancel::default(), &|done, total| {
        heard.borrow_mut().push((done, total));
    });
    assert_eq!(first.map(|s| (s.copied, s.waiting())), Ok((2, 2)));
    assert_eq!(heard.into_inner(), [(0, 2), (1, 2), (2, 2)]);
    assert_eq!(fs::read_to_string(into.join("Camera/a.jpg")).expect("copied"), "aaa");
    assert_eq!(staged(&fake, &into).kept, 2, "staged copies are not copied again");
    assert_eq!(forget(&into).expect("forgot"), 2);
    assert!(!into.join("Camera/a.jpg").exists());
    fs::write(phone.path().join("Camera/c.jpg"), "c").expect("new photo");
    let again = staged(&fake, &into);
    assert_eq!((again.copied, again.remembered, again.waiting()), (1, 2, 1), "only the new one");
}

#[test]
fn half_copied_files_are_copied_again_and_failures_are_listed() {
    let phone = phone_with(&[("Camera/a.jpg", "aaa"), ("Camera/b.jpg", "bb"), ("c.jpg", "c")]);
    let cache = tempfile::tempdir().expect("temp");
    fs::create_dir_all(cache.path().join("Camera")).expect("mkdir");
    fs::write(cache.path().join("Camera/a.jpg"), "a").expect("half a copy");
    let fake = Fake { phone: phone.path().into(), refuse: Some("Camera/b.jpg"), ..Fake::default() };
    let done = staged(&fake, cache.path());
    assert_eq!((done.copied, done.failed), (2, vec!["Camera/b.jpg: It is locked.".to_owned()]));
    assert_eq!(fs::read_to_string(cache.path().join("Camera/a.jpg")).expect("whole"), "aaa");
    let liar = Fake { phone: phone.path().into(), lie: true, ..Fake::default() };
    let other = tempfile::tempdir().expect("temp");
    assert!(
        staged(&liar, other.path()).failed.iter().all(|f| f.ends_with("did not arrive whole."))
    );
    let gone = stage(&Broken, &pixel(), other.path(), &Cancel::default(), &|_, _| {});
    assert_eq!(gone, Err("PowerShell is missing.".to_owned()));
}

#[test]
fn a_file_of_the_right_size_that_never_all_arrived_is_copied_again() {
    let phone = phone_with(&[("a.jpg", "whole"), ("b.jpg", "bb")]);
    let cache = tempfile::tempdir().expect("temp");
    let into = cache.path().join("Pixel 8");
    fs::create_dir_all(&into).expect("mkdir");
    fs::write(into.join("a.jpg"), "\0\0\0\0\0").expect("only its room is taken");
    let fake = Fake { phone: phone.path().into(), ..Fake::default() };
    let done = staged(&fake, &into);
    assert_eq!((done.copied, done.kept), (2, 0));
    assert_eq!(fs::read_to_string(into.join("a.jpg")).expect("copied"), "whole");
    assert_eq!(forget(&into).expect("forgot"), 2);
    assert!(!arrivals(&into).exists(), "nothing waits any more");
}

#[test]
fn a_device_that_goes_away_part_way_keeps_what_arrived() {
    let phone = phone_with(&[("a.jpg", "a"), ("b.jpg", "b"), ("c.jpg", "c")]);
    let fake = Fake { phone: phone.path().into(), break_after: Some(1), ..Fake::default() };
    let cache = tempfile::tempdir().expect("temp");
    let done = staged(&fake, cache.path());
    assert_eq!(done.copied, 1);
    assert_eq!(done.failed, ["b.jpg: The device went away.", "c.jpg: The device went away."]);
    let early = Fake { phone: phone.path().into(), break_after: Some(0), ..Fake::default() };
    let other = tempfile::tempdir().expect("temp");
    let failed = stage(&early, &pixel(), other.path(), &Cancel::default(), &|_, _| {});
    assert_eq!(failed, Err("The device went away.".to_owned()));
}

#[test]
fn stopping_ends_the_copy_and_nothing_left_counts_as_failed() {
    let phone = phone_with(&[("a.jpg", "a"), ("b.jpg", "b"), ("c.jpg", "c")]);
    let fake = Fake { phone: phone.path().into(), ..Fake::default() };
    let cache = tempfile::tempdir().expect("temp");
    let cancel = Cancel::default();
    let stopper = cancel.clone();
    let done = stage(&fake, &pixel(), cache.path(), &cancel, &move |done, _| {
        if done == 1 {
            stopper.request();
        }
    });
    let done = done.expect("staged");
    assert!(done.stopped && done.failed.is_empty());
    assert_eq!(done.copied, 1);
}

#[test]
fn paths_from_the_device_cannot_leave_the_staging_folder() {
    assert_eq!(safe("Camera/a:b.jpg"), Some(PathBuf::from("Camera").join("a_b.jpg")));
    assert_eq!(safe("Camera/name. "), Some(PathBuf::from("Camera").join("name")));
    for bad in ["../x.jpg", "a/../b.jpg", "", "a//b.jpg", "./a.jpg", "..."] {
        assert_eq!(safe(bad), None, "{bad}");
    }
}

#[test]
fn every_script_opens_the_way_first() {
    for script in [Script::Find, Script::List, Script::Copy] {
        assert!(script.text().contains("function Open-Route"));
    }
    assert!(Script::Copy.text().contains("CopyHere"));
    let header = Portable::new(Some("C:/x".into()), vec!["P".into(), "DCIM".into()]).header();
    assert_eq!(header, "C:/x\nP\tDCIM\n");
}

/// The real Windows shell, on a folder laid out like a phone.
#[cfg(windows)]
#[test]
fn the_windows_shell_finds_and_copies_from_a_folder() {
    let root = tempfile::tempdir().expect("temp");
    let photo = root.path().join("Phone").join("Storage").join("DCIM").join("100CAMERA");
    fs::create_dir_all(&photo).expect("mkdir");
    fs::write(photo.join("IMG_1.jpg"), b"not really a photo").expect("write");
    let found = find(&PowerShell, Some(root.path()));
    assert_eq!(found.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["Phone"]);
    let cache = tempfile::tempdir().expect("temp");
    let done = stage(&PowerShell, &found[0].1, cache.path(), &Cancel::default(), &|_, _| {});
    assert_eq!(done.map(|d| (d.copied, d.failed)), Ok((1, Vec::new())));
    let copied = fs::read(cache.path().join("100CAMERA").join("IMG_1.jpg")).expect("copied");
    assert_eq!(copied, b"not really a photo");
}
