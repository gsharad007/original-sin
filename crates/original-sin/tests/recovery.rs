//! What is left after the library's disk dies: all of it, from the backup
//! alone, on a computer that never saw the library.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use image::{DynamicImage, Rgb, RgbImage};
use sin_backup::{Plan, Way};
use sin_catalog::{
    Adjust, Albums, Area, Catalog, Edit, Face, Flag, Label, Meta, Rating, Relatives, Rotation, Tag,
    When,
};
use sin_core::{ContentHash, Place};
use sin_engine::Cancel;
use sin_library::{save_albums, write_meta, write_meta_of};

const WEDDING: &str = "1962/wedding.jpg";
const BEACH: &str = "2024/beach.jpg";

/// Everything that can be said of a photo.
fn all_said() -> Option<Meta> {
    let area = Area::from_fractions(0.4, 0.3, 0.2, 0.25);
    let edits = [
        Edit::Rate(Rating::new(5)?),
        Edit::Flag(Flag::Picked),
        Edit::Label(Some(Label::Green)),
        Edit::Favorite(true),
        Edit::AddTag(Tag::parse("Family|Weddings")?),
        Edit::Caption(Some("Outside the church".into())),
        Edit::Place(Place::try_new(48.2, 16.37, Some(171.0))),
        Edit::Rotate(Rotation::quarter_turns(1)),
        Edit::AddPerson(Face { name: "Anna Berg".into(), area }),
        Edit::Taken(When::years(1960, 1965)),
        Edit::Develop(Adjust::Exposure(12)),
        Edit::Develop(Adjust::Straighten(-15)),
        Edit::Creator(Some("Studio Berg".into())),
        Edit::Copyright(Some("The Berg family".into())),
        Edit::Note(Some("Scan again".into())),
    ];
    Some(edits.iter().fold(Meta::default(), |meta, edit| edit.applied(&meta)))
}

fn albums() -> Option<Albums> {
    let mut albums = Albums::default();
    albums.add("Family/Weddings", [Path::new(WEDDING)]);
    albums.add("Best", [Path::new(WEDDING), Path::new(BEACH)]);
    albums.save_search("Good beaches", "beach rating:4");
    albums.set_synonyms(&Tag::parse("Beach")?, "seaside, shore");
    let born = Relatives { born: "4 May 1938".into(), ..albums.relatives("Anna Berg") };
    albums.relate("Anna Berg", &born);
    Some(albums)
}

/// A library of three photos, one with a virtual copy, with all that can be
/// said of them.
fn library(root: &Path) -> Result<(), Box<dyn Error>> {
    for (index, name) in [WEDDING, BEACH, "loose.jpg"].into_iter().enumerate() {
        let shade = u8::try_from(index * 60)?;
        let picture = RgbImage::from_pixel(24, 16, Rgb([shade, 90, 200 - shade]));
        let file = root.join(name);
        fs::create_dir_all(file.parent().ok_or("no folder")?)?;
        DynamicImage::ImageRgb8(picture).save(file)?;
    }
    write_meta(root, Path::new(WEDDING), &all_said().ok_or("said")?)?;
    let copy = Edit::Develop(Adjust::Contrast(20)).applied(&Meta::default());
    write_meta_of(root, Path::new(BEACH), 1, &copy)?;
    save_albums(root, &albums().ok_or("albums")?)?;
    Ok(())
}

/// The library opened on a computer that never saw it.
fn opened(root: &Path) -> Result<Catalog, Box<dyn Error>> {
    let cache = tempfile::tempdir()?;
    let cached = sin_library::Cached { folder: Some(cache.path()), again: false };
    let opened = sin_library::open(root, cached, &Cancel::default(), &|_| {})?;
    assert!(opened.unreadable.is_empty(), "{:?}", opened.unreadable);
    Ok(opened.catalog)
}

/// Each photo and virtual copy, with its bytes and all that is said of it.
fn shown(catalog: &Catalog) -> Vec<(PathBuf, u16, ContentHash, Meta)> {
    let each = catalog.entries().iter();
    each.map(|entry| {
        (entry.path().to_owned(), entry.copy, entry.facts.content, Meta::clone(&entry.meta))
    })
    .collect()
}

#[test]
fn a_library_whose_disk_died_comes_back_with_all_that_was_said() {
    let disk = || tempfile::tempdir().unwrap();
    let (old, backup, new) = (disk(), disk(), disk());
    library(old.path()).unwrap();
    let before = opened(old.path()).unwrap();
    assert_eq!((shown(&before).len(), before.albums.clone()), (4, albums().unwrap()));
    assert!(shown(&before).iter().any(|(_, _, _, meta)| Some(meta) == all_said().as_ref()));
    let plan = Plan {
        library: old.path(),
        backup: backup.path(),
        stamp: "2026-12-24 09-00",
        deep: false,
        scans: None,
    };
    let kept = sin_backup::back_up(plan, &[], &Cancel::default(), &|_, _| {}).unwrap();
    assert!(kept.failed.is_empty(), "{:?}", kept.failed);
    old.close().unwrap();
    let way = Way { backup: backup.path(), library: new.path(), others: &[], scans: None };
    let watched: sin_backup::Watched<'_> = (&Cancel::default(), &|_, _| {});
    let found = sin_backup::compare(way, false, watched).unwrap().unwrap();
    let order = sin_backup::Order { missing: found.missing.files, replacing: vec![] };
    let back = sin_backup::bring_back(way, (&order, "2026-12-25 10-00"), watched).unwrap();
    assert!(back.failed.is_empty(), "{:?}", back.failed);
    let after = opened(new.path()).unwrap();
    assert_eq!(shown(&after), shown(&before));
    assert_eq!(after.albums, before.albums);
}
