//! A library on disk opened, backed up, and a Takeout compared with it.

use std::fs;
use std::path::Path;

use sin_backup::{Plan, back_up};
use sin_core::{Decisions, Layout};
use sin_engine::{Cancel, ScanOptions, Thoroughness, choose_roots, scan};
use sin_library::{Cached, open};

use super::samples::write_library;
use super::{Bench, Done};

const PHOTOS: u64 = 6_000;
/// How many of the library's photos the Takeout holds too.
const SENT: u64 = 1_500;

pub(super) fn run(bench: &Bench) -> Done {
    if !bench.wants_any(&["open", "takeout", "back up", "sidecar"]) {
        return Ok(());
    }
    let (library, cache) = (tempfile::tempdir()?, tempfile::tempdir()?);
    write_library(library.path(), PHOTOS)?;
    opened(bench, library.path(), cache.path())?;
    sidecars(bench, library.path())?;
    compared(bench, library.path())?;
    backed_up(bench, library.path())
}

fn opened(bench: &Bench, root: &Path, cache: &Path) -> Done {
    let (cancel, quiet) = (Cancel::default(), |_| {});
    let found = |cached| open(root, cached, &cancel, &quiet).map(|opened| opened.catalog.len());
    bench.time("open a library, new", || found(Cached::default()))?;
    let kept = Cached { folder: Some(cache), again: false };
    found(kept)?;
    bench.time("open a library, kept", || found(kept))
}

fn sidecars(bench: &Bench, root: &Path) -> Done {
    let found = open(root, Cached::default(), &Cancel::default(), &|_| {})?;
    let photos: Vec<_> = found.catalog.files().filter(|entry| !entry.meta.is_empty()).collect();
    bench.time("sidecars read", || {
        photos.iter().filter(|photo| sin_library::read_meta(root, photo.path()).is_empty()).count()
    })?;
    bench.time("sidecars written", || {
        photos
            .iter()
            .filter(|photo| sin_library::write_meta(root, photo.path(), &photo.meta).is_err())
            .count()
    })
}

fn compared(bench: &Bench, library: &Path) -> Done {
    if !bench.wants("takeout") {
        return Ok(());
    }
    let sent = tempfile::tempdir()?;
    write_library(&sent.path().join("Photos"), SENT)?;
    let roots = choose_roots(library, sent.path())?;
    let (cancel, quiet) = (Cancel::default(), |_| {});
    for (name, depth) in
        [("takeout, quick", Thoroughness::Quick), ("takeout, deep", Thoroughness::Deep)]
    {
        let options = ScanOptions::new(depth);
        bench.time(name, || {
            let found = scan(&roots, &options, &cancel, &quiet).ok()?;
            let plan = sin_core::Plan::new(
                &found.library,
                &found.takeout,
                found.judgements,
                Layout::default(),
            );
            Some(plan.actions(&Decisions::default()).len())
        })?;
    }
    Ok(())
}

fn backed_up(bench: &Bench, library: &Path) -> Done {
    if !bench.wants("back up") {
        return Ok(());
    }
    let place = tempfile::tempdir()?;
    let backup = place.path().join("backup");
    fs::create_dir_all(&backup)?;
    let plan = Plan { library, backup: &backup, stamp: "now", deep: false, scans: None };
    let copied = |plan| back_up(plan, &[], &Cancel::default(), &|_, _| {});
    bench.time("back up, all new", || {
        fs::remove_dir_all(&backup).and_then(|()| fs::create_dir_all(&backup)).ok()?;
        copied(plan).ok()
    })?;
    bench.time("back up, nothing new", || copied(plan))
}
