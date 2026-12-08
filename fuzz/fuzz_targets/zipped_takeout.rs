#![no_main]

use libfuzzer_sys::fuzz_target;
use sin_engine::choose_roots;

#[path = "common.rs"]
mod common;

fuzz_target!(|data: &[u8]| {
    let (library, takeout) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let archive = takeout.path().join("export.zip");
    std::fs::write(&archive, data).unwrap();
    let Ok(roots) = choose_roots(library.path(), &archive) else { return };
    if let Some(found) = common::settle(&roots) {
        common::import_everything(&roots, found);
    }
});
