use std::path::PathBuf;

use original_sin::model::{Model, Msg, ScanEnd, Side};
use sin_core::{ContentHash, Dimensions, Facts, LocalSecond, MediaKind, VisualHash};
use sin_engine::Scan;

fn photo(path: &str, label: u8, taken: Option<&str>) -> Facts {
    Facts {
        bytes: 1000,
        local: taken.and_then(LocalSecond::parse_exif),
        shape: Dimensions::try_new(4000, 3000),
        visual: taken.map(|_| VisualHash::from_bits(0)),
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
    judged(library, takeout)
}

fn judged(library: Vec<Facts>, takeout: Vec<Facts>) -> Scan {
    let judgements = sin_core::judge(&library, &takeout);
    Scan {
        library,
        takeout,
        judgements,
        unreadable: vec![],
        keepsakes: sin_core::Keepsakes::default(),
        reuse: sin_engine::Reuse::default(),
        unkept: None,
    }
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
    judged(library, takeout)
}

/// The parts of an export: its first `count` zips, and those missing.
pub(crate) fn parts(count: usize, missing: Vec<u32>) -> sin_engine::Parts {
    let zips = (1..=count).map(|n| format!("/a-{n}.zip").into()).collect();
    sin_engine::Parts { zips, missing }
}

/// A scan of photos the library already has, the Takeout saying that each
/// is a favourite in the album Paris.
pub(crate) fn telling_scan(covered: u8) -> Scan {
    let mut scan = scan_with(0, covered, 0);
    let extras = sin_core::Extras::new(true, [], ["Paris"]);
    scan.keepsakes.brought =
        scan.takeout.iter().map(|facts| (facts.path.clone(), extras.clone())).collect();
    scan
}

/// The merge with both folders chosen.
pub(crate) fn chosen() -> Model {
    let mut model = Model::default();
    drop(model.step(Msg::Picked(Side::Library, "/photos".into())));
    drop(model.step(Msg::Picked(Side::Takeout, "/takeout".into())));
    model
}

/// What this scan found, before anything is chosen.
pub(crate) fn found(scan: Scan) -> Model {
    let mut model = chosen();
    drop(model.step(Msg::StartScan));
    drop(model.step(Msg::ScanEnded(ScanEnd::Done(Box::new(scan)))));
    model
}
