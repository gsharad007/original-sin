use image::{DynamicImage, RgbImage};
use sin_catalog::{Edit, Rating, Tag};
use sin_engine::Cancel;
use sin_imaging::picture::encode_jpeg;

use super::*;
use crate::folders;
use crate::{Opened, read_meta, write_meta};

/// A library with a photo of its own, and a disk added to it with two.
struct Desk {
    folder: tempfile::TempDir,
}

impl Desk {
    fn new() -> Self {
        let desk = Self { folder: tempfile::tempdir().expect("temp") };
        for photo in [desk.root().join("own.jpg"), desk.photo("a.jpg"), desk.photo("2020/b.jpg")] {
            fs::create_dir_all(photo.parent().expect("folder")).expect("folder");
            // WHY: each photo is of another size, so its bytes are its own
            let side = u32::try_from(photo.as_os_str().len()).expect("small");
            let picture = DynamicImage::ImageRgb8(RgbImage::new(side, 10));
            fs::write(photo, encode_jpeg(&picture, 80)).expect("photo");
        }
        folders::add(&desk.root(), &desk.disk()).expect("added");
        desk
    }

    fn root(&self) -> PathBuf {
        self.folder.path().join("library")
    }

    fn disk(&self) -> PathBuf {
        self.folder.path().join("disk")
    }

    fn photo(&self, name: &str) -> PathBuf {
        self.disk().join(name)
    }

    fn cache(&self) -> PathBuf {
        self.folder.path().join("cache")
    }

    fn open(&self) -> Opened {
        crate::open(&self.root(), Some(&self.cache()), &Cancel::default(), &|_| {}).expect("opened")
    }

    fn write(&self, name: &str, copy: u16, meta: &Meta) -> Vec<String> {
        let item = (self.photo(name), copy, meta.clone());
        write(&self.root(), Some(&crate::scans(&self.cache())), &[item])
    }

    fn unplug(&self) {
        fs::rename(self.disk(), self.folder.path().join("away")).expect("unplugged");
    }

    fn plug_in(&self) {
        fs::rename(self.folder.path().join("away"), self.disk()).expect("plugged in");
    }

    /// The stars of each photo on the disk, as opened.
    fn stars(&self) -> Vec<(String, u8)> {
        let opened = self.open();
        assert!(opened.unreadable.is_empty(), "{:?}", opened.unreadable);
        let on_disk = opened.catalog.entries().iter().filter(|e| e.path().is_absolute());
        let mut stars: Vec<_> = on_disk.map(|e| (e.name(), e.meta.rating.stars())).collect();
        stars.sort();
        stars
    }
}

fn rated(stars: u8) -> Meta {
    Edit::Rate(Rating::new(stars).expect("stars")).applied(&Meta::default())
}

fn tagged(meta: &Meta, tag: &str) -> Meta {
    Edit::AddTag(Tag::parse(tag).expect("tag")).applied(meta)
}

fn named(stars: &[(String, u8)]) -> Vec<(&str, u8)> {
    stars.iter().map(|(name, stars)| (name.as_str(), *stars)).collect()
}

#[test]
fn photos_on_a_disk_not_plugged_in_are_shown_and_edited_until_it_is_back() {
    let desk = Desk::new();
    write_meta(&desk.root(), &desk.photo("a.jpg"), &rated(3)).expect("sidecar");
    let there = desk.open();
    assert_eq!(there.folders, [(desk.disk(), true)]);
    assert_eq!(desk.write("a.jpg", 1, &rated(1)), Vec::<String>::new(), "a copy, made since");
    desk.unplug();
    let away = desk.open();
    assert_eq!(away.folders, [(desk.disk(), false)]);
    let facts = |opened: &Opened| {
        let entries = opened.catalog.entries().iter().filter(|e| !e.is_copy());
        entries.map(|e| format!("{:?}", e.facts)).collect::<Vec<_>>()
    };
    assert_eq!(facts(&away), facts(&there), "all that was known of them");
    assert_eq!(named(&desk.stars()), [("a.jpg", 3), ("a.jpg (copy 1)", 1), ("b.jpg", 0)]);
    for (name, copy, stars) in [("a.jpg", 1, 5), ("2020/b.jpg", 0, 2), ("2020/b.jpg", 0, 4)] {
        assert_eq!(desk.write(name, copy, &rated(stars)), Vec::<String>::new());
    }
    let edited = [("a.jpg", 3), ("a.jpg (copy 1)", 5), ("b.jpg", 4)];
    assert_eq!(named(&desk.stars()), edited);
    desk.plug_in();
    assert_eq!(named(&desk.stars()), edited);
    assert_eq!(read_meta(&desk.root(), &desk.photo("2020/b.jpg")), rated(4), "beside the photo");
    assert_eq!(fs::read_to_string(notes::waiting(&desk.root())).expect("waiting"), "");
}

/// Where Linux and macOS put a disk is a folder that stays, empty.
#[test]
fn an_added_folder_that_held_photos_and_holds_nothing_is_away() {
    let desk = Desk::new();
    drop(desk.open());
    desk.unplug();
    fs::create_dir(desk.disk()).expect("an empty mount point");
    assert_eq!(desk.open().folders, [(desk.disk(), false)]);
    assert_eq!(desk.stars().len(), 2);
    let scans = crate::scans(&desk.cache());
    assert!(!is_here(&desk.disk(), Some(&scans)));
    let empty = desk.folder.path().join("empty");
    fs::create_dir(&empty).expect("empty");
    assert!(is_here(&empty, Some(&scans)) && is_here(&empty, None), "it never held any");
}

#[test]
fn a_sidecar_changed_on_another_computer_keeps_the_tags_of_both() {
    let desk = Desk::new();
    let (root, photo) = (desk.root(), desk.photo("a.jpg"));
    write_meta(&root, &photo, &tagged(&rated(1), "sea")).expect("sidecar");
    drop(desk.open());
    desk.unplug();
    let edited = tagged(&tagged(&rated(4), "sea"), "sun");
    assert_eq!(desk.write("a.jpg", 0, &edited), Vec::<String>::new());
    desk.plug_in();
    write_meta(&root, &photo, &tagged(&rated(2), "sand")).expect("changed elsewhere");
    drop(desk.open());
    let kept = read_meta(&root, &photo);
    assert_eq!(kept, tagged(&edited, "sand"), "the newer stars, and every tag");
}

#[test]
fn what_is_said_as_a_disk_comes_back_is_not_undone_by_what_waited() {
    let desk = Desk::new();
    drop(desk.open());
    desk.unplug();
    assert_eq!(desk.write("a.jpg", 0, &rated(2)), Vec::<String>::new());
    desk.plug_in();
    assert_eq!(desk.write("a.jpg", 0, &rated(5)), Vec::<String>::new(), "before it is read");
    assert_eq!(named(&desk.stars()), [("a.jpg", 5), ("b.jpg", 0)]);
}

#[test]
fn what_is_said_while_the_photos_are_read_is_noted() {
    let desk = Desk::new();
    let entries = desk.open().catalog.entries().to_vec();
    let scans = crate::scans(&desk.cache());
    let keeping = Keeping::start(&desk.disk(), &scans);
    assert_eq!(desk.write("a.jpg", 0, &rated(5)), Vec::<String>::new());
    keeping.finish(&entries).expect("noted");
    desk.unplug();
    assert_eq!(named(&desk.stars()), [("a.jpg", 5), ("b.jpg", 0)]);
}

#[test]
fn a_photo_gone_from_its_disk_says_so() {
    let desk = Desk::new();
    drop(desk.open());
    let gone = desk.write("gone.jpg", 0, &rated(1));
    assert!(gone.first().is_some_and(|why| why.ends_with("the photo is gone")), "{gone:?}");
    desk.unplug();
    assert_eq!(desk.write("a.jpg", 0, &rated(2)), Vec::<String>::new());
    desk.plug_in();
    fs::remove_file(desk.photo("a.jpg")).expect("deleted elsewhere");
    let unreadable = desk.open().unreadable;
    assert_eq!(unreadable.len(), 1, "{unreadable:?}");
    assert_eq!(desk.stars().len(), 1, "and it is said once");
}

#[test]
fn what_cannot_be_written_once_the_disk_is_back_goes_on_waiting() {
    let desk = Desk::new();
    drop(desk.open());
    desk.unplug();
    assert_eq!(desk.write("a.jpg", 0, &rated(4)), Vec::<String>::new());
    desk.plug_in();
    let in_the_way = desk.photo("a.jpg.xmp/note");
    fs::create_dir_all(&in_the_way).expect("a folder where the sidecar goes");
    let failed = desk.open().unreadable;
    assert_eq!(failed.len(), 1, "{failed:?}");
    assert_eq!(failed[0].path, desk.photo("a.jpg"));
    fs::remove_dir(&in_the_way).expect("made way");
    fs::remove_dir(desk.photo("a.jpg.xmp")).expect("made way");
    assert_eq!(named(&desk.stars()), [("a.jpg", 4), ("b.jpg", 0)]);
}
