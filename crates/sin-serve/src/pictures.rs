//! A photo's pictures as the page asks for them, and the file itself.

use std::fs::File;
use std::sync::{Mutex, PoisonError};

use image::{DynamicImage, RgbaImage};
use sin_catalog::{Entry, Making, Original};
use sin_imaging::develop::developed;
use sin_imaging::picture::{base_or_kept, developed_thumbnail, encode_jpeg, rotated};
use sin_output::embed::embed;
use sin_output::export::Format;
use sin_output::record;

use crate::library::Library;
use crate::reply::Reply;
use crate::request::Request;

/// The longest side of a picture that fills a screen.
const SCREEN: u32 = 2048;
const QUALITY: u8 = 82;

/// Held while a large picture is made: one at a time, so phones do not
/// take the whole computer.
#[derive(Default)]
pub(crate) struct Easel(Mutex<()>);

/// A small picture of a photo, for the grid.
pub(crate) fn small(library: &Library, entry: &Entry) -> Reply {
    let (path, content) = (entry.path(), entry.facts.content);
    let cache = library.cache.as_deref();
    let made = developed_thumbnail(&library.root, path, content, cache, &entry.meta.develop);
    made.map_or_else(Reply::not_found, |made| Reply::jpeg(jpeg(entry, made)))
}

/// A photo as large as a screen shows it, which says how it was made, as
/// a browser may save it.
pub(crate) fn large(library: &Library, entry: &Entry, easel: &Easel) -> Reply {
    let _turn = easel.0.lock().unwrap_or_else(PoisonError::into_inner);
    let recipe = &entry.meta.develop;
    let side = if recipe.crop.is_some() { SCREEN * 2 } else { SCREEN };
    let kept = (entry.facts.content, library.cache.as_deref());
    let whole = base_or_kept((&library.root, entry.path()), kept, side);
    let made = whole.map(|whole| jpeg(entry, developed(&whole, recipe, Some(SCREEN))));
    let told = made.and_then(|made| embed(&made, None, &making(entry)).ok());
    told.map_or_else(Reply::not_found, Reply::jpeg)
}

/// The picture turned as the photo is shown.
fn jpeg(entry: &Entry, made: RgbaImage) -> Vec<u8> {
    encode_jpeg(&rotated(DynamicImage::ImageRgba8(made), entry.meta.rotation), QUALITY)
}

/// How the photo's large picture is made.
fn making(entry: &Entry) -> Making {
    let edits = (entry.meta.rotation, entry.meta.develop.clone());
    let original = Original::new(entry.path(), entry.facts.content, edits);
    record::copy(original, (Format::Jpeg { quality: QUALITY }, Some(SCREEN), None))
}

/// The file as it is, to be watched or, if asked, saved.
pub(crate) fn original(library: &Library, entry: &Entry, request: &Request) -> Reply {
    let file = File::open(library.root.join(entry.path()));
    let Ok(reply) = file.and_then(|file| Reply::file(file, request)) else {
        return Reply::not_found();
    };
    let reply = reply.with("Content-Type", kind(entry));
    let name = sin_cloud::http::encode(&entry.name());
    let saved = format!("attachment; filename*=UTF-8''{name}");
    if request.asked("save").is_some() { reply.with("Content-Disposition", saved) } else { reply }
}

/// What browsers call the kinds of files they show.
const KINDS: &[(&str, &[&str])] = &[
    ("image/jpeg", &["jpg", "jpeg"]),
    ("image/png", &["png"]),
    ("image/webp", &["webp"]),
    ("image/gif", &["gif"]),
    ("image/heic", &["heic", "heif", "hif"]),
    ("image/avif", &["avif"]),
    // WHY: a phone's MOV plays in every browser that knows its codec, but only when called MP4
    ("video/mp4", &["mp4", "m4v", "mov"]),
    ("video/webm", &["webm"]),
];

/// What a browser calls this kind of file; it saves those it does not know.
fn kind(entry: &Entry) -> &'static str {
    let extension = entry.path().extension().unwrap_or_default().to_ascii_lowercase();
    let is_it = |names: &[&str]| extension.to_str().is_some_and(|name| names.contains(&name));
    let known = KINDS.iter().find(|(_, names)| is_it(names));
    known.map_or("application/octet-stream", |(kind, _)| kind)
}

#[cfg(test)]
mod tests {
    use sin_catalog::Rotation;

    use super::*;
    use crate::tests::{asking, on_disk};

    /// The picture a reply sends.
    fn sent(reply: Reply) -> Vec<u8> {
        let mut sent = Vec::new();
        reply.send(&mut sent, true).expect("sent");
        let start = sent.windows(4).position(|end| end == b"\r\n\r\n").expect("a head") + 4;
        sent.split_off(start)
    }

    fn size(reply: Reply) -> (u32, u32) {
        let picture = image::load_from_memory(&sent(reply)).expect("a picture");
        (picture.width(), picture.height())
    }

    #[test]
    fn pictures_are_made_turned_and_never_larger_than_the_photo() {
        let (_folder, library) = on_disk();
        let mut entry = library.catalog.get(0).expect("a photo").clone();
        assert_eq!(size(small(&library, &entry)), (256, 128));
        assert_eq!(size(large(&library, &entry, &Easel::default())), (400, 200));
        entry.meta.rotation = Rotation::from_degrees(90).expect("a turn");
        let turned = large(&library, &entry, &Easel::default());
        let turned = sent(turned);
        let told = sin_catalog::xmp::making_in(&turned).expect("how it was made");
        let edits = (entry.meta.rotation, entry.meta.develop.clone());
        assert_eq!(told.originals, [Original::new(entry.path(), entry.facts.content, edits)]);
        assert!(!told.what.is_empty() && !told.settings.is_empty(), "{told:?}");
        let turned = image::load_from_memory(&turned).expect("a picture");
        assert_eq!((turned.width(), turned.height()), (200, 400));
    }

    #[test]
    fn a_photo_that_is_not_there_has_no_picture() {
        let (folder, library) = on_disk();
        let entry = library.catalog.get(0).expect("a photo").clone();
        std::fs::remove_file(folder.path().join("trips/ada.jpg")).expect("gone");
        let gone = [
            small(&library, &entry),
            large(&library, &entry, &Easel::default()),
            original(&library, &entry, &asking("/file")),
        ];
        assert!(gone.into_iter().all(|reply| reply.sent().starts_with("HTTP/1.1 404")));
    }

    #[test]
    fn the_file_is_shown_or_saved_under_its_name() {
        let (_folder, library) = on_disk();
        let entry = library.catalog.get(0).expect("a photo").clone();
        let sent = original(&library, &entry, &asking("/file")).sent();
        assert!(sent.contains("Content-Type: image/jpeg") && !sent.contains("Disposition"));
        let sent = original(&library, &entry, &asking("/file?save=1")).sent();
        assert!(sent.contains("attachment; filename*=UTF-8''ada.jpg\r\n"));
    }

    #[test]
    fn every_kind_of_file_has_a_name() {
        let kinds = ["a.JPG", "a.png", "a.webp", "a.gif", "a.hif", "a.avif", "a.webm", "a.mov"];
        let kinds = kinds.map(|name| kind(&crate::tests::photo(name, 1)));
        assert!(kinds.iter().all(|kind| *kind != "application/octet-stream"));
        assert_eq!(kind(&crate::tests::photo("a.nef", 1)), "application/octet-stream");
    }
}
