#![allow(dead_code, reason = "each test crate uses a different part of the shared support")]

use std::path::PathBuf;

use original_sin::model::{Model, Msg, Side};
use sin_core::{ContentHash, Dimensions, Facts, LocalSecond, MediaKind};
use sin_engine::Scan;

fn photo(path: &str, label: u8, taken: Option<&str>) -> Facts {
    Facts {
        bytes: 1000,
        local: taken.and_then(LocalSecond::parse_exif),
        shape: Dimensions::try_new(4000, 3000),
        ..Facts::bare(PathBuf::from(path), MediaKind::Photo, ContentHash::from_bytes([label; 32]))
    }
}

pub(crate) fn richer_scan(count: u8) -> Scan {
    let library: Vec<Facts> = (0..count)
        .map(|n| Facts {
            shape: Dimensions::try_new(1000, 750),
            ..photo(&format!("lib/r{n}.jpg"), 1 + n, Some(&format!("2024:03:15 10:20:{n:02}")))
        })
        .collect();
    let takeout: Vec<Facts> = (0..count)
        .map(|n| photo(&format!("t/r{n}.jpg"), 100 + n, Some(&format!("2024:03:15 10:20:{n:02}"))))
        .collect();
    let judgements = sin_core::judge(&library, &takeout);
    Scan { library, takeout, judgements, unreadable: vec![] }
}

pub(crate) fn scan_with(import: u8, covered: u8, doubtful: u8) -> Scan {
    let mut library: Vec<Facts> =
        (0..covered).map(|n| photo(&format!("lib/c{n}.jpg"), 100 + n, None)).collect();
    let mut takeout: Vec<Facts> =
        (0..covered).map(|n| photo(&format!("t/c{n}.jpg"), 100 + n, None)).collect();
    takeout.extend((0..import).map(|n| photo(&format!("t/i{n}.jpg"), 50 + n, None)));
    if doubtful > 0 {
        library.push(photo("lib/shot.jpg", 1, Some("2024:03:15 10:20:30")));
        takeout.extend(
            (0..doubtful)
                .map(|n| photo(&format!("t/d{n}.jpg"), 10 + n, Some("2024:03:15 10:20:30"))),
        );
    }
    let judgements = sin_core::judge(&library, &takeout);
    Scan { library, takeout, judgements, unreadable: vec![] }
}

/// The merge with both folders chosen.
pub(crate) fn chosen() -> Model {
    let mut model = Model::default();
    drop(model.step(Msg::Picked(Side::Library, "/photos".into())));
    drop(model.step(Msg::Picked(Side::Takeout, "/takeout".into())));
    model
}
