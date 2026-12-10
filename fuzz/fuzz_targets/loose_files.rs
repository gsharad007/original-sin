#![no_main]

use libfuzzer_sys::fuzz_target;
use sin_engine::choose_roots;

#[path = "common.rs"]
mod common;

fuzz_target!(|data: &[u8]| {
    let Some((head, rest)) = data.split_at_checked(2) else { return };
    let split = usize::from(u16::from_be_bytes([head[0], head[1]]));
    let (photo, json) = rest.split_at(split.min(rest.len()));
    let (library, takeout) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let folder = takeout.path().join("Photos from 2024");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("a.jpg"), photo).unwrap();
    std::fs::write(folder.join("b.mp4"), photo).unwrap();
    std::fs::write(folder.join("a.jpg.supplemental-metadata.json"), json).unwrap();
    let Ok(roots) = choose_roots(library.path(), takeout.path()) else { return };
    if let Some(found) = common::settle(&roots) {
        common::import_everything(&roots, found);
    }
});
