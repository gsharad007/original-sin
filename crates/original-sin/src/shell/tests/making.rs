//! Everything that makes files does so in the background and says when it
//! is done.

use super::*;

#[test]
fn sheets_and_picasa_albums_are_made_in_the_background() {
    let folder = tempfile::tempdir().expect("temp");
    let root = folder.path().to_path_buf();
    let mut shell = shell();
    let sheet = library::Cmd::Sheet {
        root: root.clone(),
        items: Vec::new(),
        folder: root.clone(),
        again: None,
    };
    ran(&mut shell, sheet, |m| matches!(m, Tool(Finished(Kind::Sheet, _))));
    ran(&mut shell, library::Cmd::ReadPicasa { root }, |m| matches!(m, Tool(Picasa(_))));
    assert!(shell.stops.contains_key(&Kind::Sheet) && shell.stops.contains_key(&Kind::Picasa));
}

#[test]
fn pages_collages_and_place_names_are_made_in_the_background() {
    let folder = tempfile::tempdir().expect("temp");
    let root = folder.path().to_path_buf();
    let mut shell = shell();
    shell.web = Canned::new(Err(Failure::Network("offline".into())));
    let to = library::print::Destination::Folder(root.join("pages"));
    let options = sin_output::print::PrintOptions::default();
    let pages = library::print::Pages { root: root.clone(), items: Vec::new(), options, to };
    ran(&mut shell, library::Cmd::Print(pages), |m| matches!(m, library::Msg::Print(_)));
    let options = sin_stitch::collage::CollageOptions::default();
    let making = library::collage::Making { root, items: Vec::new(), options };
    let making = library::Cmd::Collage(making);
    ran(&mut shell, making, |m| {
        matches!(m, library::Msg::Collage(library::collage::Msg::Made(..)))
    });
    ran(&mut shell, library::Cmd::Places, |m| matches!(m, Tool(library::tools::Msg::Places(_))));
    let kinds = [Kind::Print, Kind::Collage, Kind::Places];
    assert!(kinds.iter().all(|k| shell.stops.contains_key(k)));
}

#[test]
fn merges_and_panoramas_are_made_in_the_background() {
    let folder = tempfile::tempdir().expect("temp");
    let root = folder.path().to_path_buf();
    let mut shell = shell();
    let merging = library::merge::Merging { root: root.clone(), items: Vec::new() };
    let merged =
        |m: &library::Msg| matches!(m, library::Msg::Merge(library::merge::Msg::Merged(..)));
    ran(&mut shell, library::Cmd::Merge(merging), merged);
    let stitching = library::stitch::Stitching { root, items: Vec::new() };
    let stitched =
        |m: &library::Msg| matches!(m, library::Msg::Stitch(library::stitch::Msg::Stitched(..)));
    ran(&mut shell, library::Cmd::Stitch(stitching), stitched);
    assert!([Kind::Merge, Kind::Stitch].iter().all(|k| shell.stops.contains_key(k)));
}

#[test]
fn slideshows_are_made_in_the_background() {
    let folder = tempfile::tempdir().expect("temp");
    let root = folder.path().to_path_buf();
    let mut shell = shell();
    let showing = library::slideshow::Showing {
        root,
        items: Vec::new(),
        options: SlideshowOptions::default(),
    };
    let shown = |m: &library::Msg| {
        matches!(m, library::Msg::Slideshow(library::slideshow::Msg::Made(Err(_))))
    };
    ran(&mut shell, library::Cmd::Slideshow(showing), shown);
    assert!(shell.stops.contains_key(&Kind::Slideshow));
}

#[test]
fn scans_are_split_in_the_background() {
    let folder = tempfile::tempdir().expect("temp");
    let splitting =
        library::prints::Splitting { root: folder.path().into(), items: Vec::new(), print: None };
    let split = |m: &library::Msg| matches!(m, library::Msg::Prints(library::prints::Msg::Split(split)) if split.scans.is_empty());
    ran(&mut shell(), library::Cmd::Split(splitting), split);
}

#[test]
fn growing_up_videos_are_made_in_the_background() {
    let folder = tempfile::tempdir().expect("temp");
    let making = library::growing::Making {
        root: folder.path().to_path_buf(),
        person: "Ana".into(),
        photos: Vec::new(),
        options: sin_video::grow::GrowOptions::default(),
        music: None,
    };
    let made =
        |m: &library::Msg| matches!(m, library::Msg::Growing(library::growing::Msg::Made(Err(_))));
    ran(&mut shell(), library::Cmd::Grow(Box::new(making)), made);
}
