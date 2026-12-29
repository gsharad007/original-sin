//! What several modules' tests need.

use std::path::Path;

use sin_catalog::{Albums, Catalog, Entry, Meta};
use sin_core::{ContentHash, Facts, LocalSecond, MediaKind};
use tempfile::TempDir;
use time::{Date, Month};

use crate::door::Code;
use crate::library::Library;
use crate::request::Request;

/// 15 June 2019, at noon.
const TAKEN: i64 = 1_560_600_000;

pub(crate) fn code() -> Code {
    Code::parse("abcdefgh").expect("a code")
}

pub(crate) fn asking(target: &str) -> Request {
    let text = format!("GET {target} HTTP/1.1\r\nhost: 127.0.0.1\r\n\r\n");
    Request::read(&mut text.as_bytes()).expect("read").expect("a request")
}

pub(crate) fn photo(path: &str, content: u8) -> Entry {
    let content = ContentHash::from_bytes([content; 32]);
    let taken = LocalSecond::from_unix(TAKEN - 86_400 * i64::from(content.as_bytes()[0] == 1));
    let facts = Facts::bare(path.into(), MediaKind::Photo, content);
    Entry::new(Facts { local: Some(taken), ..facts }, Meta::default())
}

/// Ada in Rome, and the beach the day after, a favourite.
pub(crate) fn library() -> Library {
    let mut ada = photo("trips/ada.jpg", 1);
    ada.meta.caption = Some("Ada".into());
    ada.meta.people.push(sin_catalog::Face { name: "Ada".into(), area: None });
    let mut beach = photo("trips/beach.jpg", 2);
    beach.meta.favorite = true;
    let mut albums = Albums::default();
    let _new = albums.add("Rome", [Path::new("trips/ada.jpg")]);
    let catalog = Catalog::new(vec![ada, beach], albums);
    Library {
        overview: catalog.overview(),
        catalog,
        today: Date::from_calendar_date(2020, Month::May, 1).expect("a day"),
        ..Library::default()
    }
}

/// The same library, with Ada's photo in a folder.
pub(crate) fn on_disk() -> (TempDir, Library) {
    let folder = tempfile::tempdir().expect("temp");
    std::fs::create_dir(folder.path().join("trips")).expect("mkdir");
    let ada = folder.path().join("trips/ada.jpg");
    image::RgbImage::new(400, 200).save(ada).expect("a photo");
    let root = folder.path().to_path_buf();
    (folder, Library { root, ..library() })
}
