//! Effects of the import wizard: folder pickers, scanning, copying, reports.

use std::fs::File;
use std::path::{Path, PathBuf};

use sin_core::{Action, Roots};
use sin_engine::{
    Cancel, Cancelled, Chosen, Kept, Outcome, Progress, RootsFailure, Scan, ScanOptions,
    choose_roots,
};
use sin_imaging::picture;

use super::dialogs::{pick_folder, pick_zip, save_file};
use super::system::open_path;
use super::{Post, cache_folder, detach};
use crate::app::tasks;
use crate::model::{Beside, Cmd, Msg, ScanEnd, ScanRequest, Seen, Side, gains_of};

mod preview;

/// The name a report has unless the user gives it another.
const REPORT: &str = "original-sin-report.csv";

pub(super) fn run(command: Cmd, post: Post, cancel: &mut Cancel) {
    match command {
        Cmd::PickFolder(side) => detach(move || picked(side, pick_folder(), &post)),
        Cmd::PickZip => detach(move || picked(Side::Takeout, pick_zip(), &post)),
        Cmd::LoadPreview { request, path } => detach(move || preview::load(&request, path, &post)),
        Cmd::Cancel => cancel.request(),
        Cmd::SaveReport { actions, outcomes, scan } => {
            detach(move || {
                let outcomes = outcomes.as_deref().map(Vec::as_slice);
                let found = (scan.as_ref(), actions.as_slice(), outcomes);
                save_report(save_file(REPORT), found, &post);
            });
        }
        Cmd::LookAt(library) => detach(move || post.send(Msg::LibrarySeen(seen(&library)))),
        Cmd::Weigh(scan, actions) => detach(move || weigh(&scan, &actions, &post)),
        Cmd::KeepChoices { request, choices } => keep_choices(scans_folder(), &request, &choices),
        Cmd::OpenFolder(path) => detach(move || open_path(&path, &post)),
        long => start(long, post, cancel),
    }
}

fn start(command: Cmd, post: Post, cancel: &mut Cancel) {
    match command {
        Cmd::CountParts(zip) => detach(move || count_parts(zip, &post)),
        Cmd::Measure { request, path, other } => {
            detach(move || measure(&request, (path, &other), &post));
        }
        Cmd::Scan(request) => {
            afresh(cancel, move |cancel| scan_in_background(&request, cancel, &post));
        }
        Cmd::Absolve { request, jobs } => {
            afresh(cancel, move |cancel| absolve_in_background(&request, &jobs, cancel, &post));
        }
        _ => {}
    }
}

/// Starts work that can be stopped by itself.
fn afresh(cancel: &mut Cancel, work: impl FnOnce(&Cancel) + Send + 'static) {
    *cancel = Cancel::default();
    let cancel = cancel.clone();
    detach(move || work(&cancel));
}

fn picked(side: Side, path: Option<PathBuf>, post: &Post) {
    if let Some(path) = path {
        post.send(Msg::Picked(side, path));
    }
}

fn roots_of(request: &ScanRequest) -> Result<Roots, RootsFailure> {
    choose_roots(&request.library, request.source())
}

fn measure(request: &ScanRequest, (path, other): (PathBuf, &Beside), post: &Post) {
    if let Some(both) = measured(request, &path, other) {
        post.send(Msg::Measured(path, both));
    }
}

/// How sharp a file in doubt is and the photo beside it, if both can be
/// opened.
fn measured(request: &ScanRequest, path: &Path, other: &Beside) -> Option<[u16; 2]> {
    let roots = roots_of(request).ok()?;
    let taken = |path: &Path| sin_engine::read_takeout_file(&roots, path).ok();
    let beside = match other {
        Beside::Takeout(other) => (taken(other)?, other),
        Beside::Library(other) => (std::fs::read(request.library.join(other)).ok()?, other),
    };
    Some([sharpness(&taken(path)?, path)?, sharpness(&beside.0, beside.1)?])
}

fn sharpness(bytes: &[u8], path: &Path) -> Option<u16> {
    let picture = picture::decode_at(bytes, path, sin_sight::quality::SHARPNESS_SIDE)?;
    Some(sin_sight::quality::sharpness(&picture.to_luma8()))
}

fn count_parts(zip: PathBuf, post: &Post) {
    let parts = sin_engine::parts_of_export(&zip);
    post.send(Msg::PartsCounted(zip, parts));
}

fn seen(library: &Path) -> Seen {
    let (layout, free) = (sin_engine::followed_layout(library), sin_engine::free_space(library));
    Seen { library: library.to_path_buf(), layout, free }
}

fn weigh(scan: &Scan, actions: &[Action], post: &Post) {
    post.send(Msg::Weighed(gains_of(scan, actions)));
}

/// Written at once, in the order they were made: they are small.
fn keep_choices(scans: Option<PathBuf>, request: &ScanRequest, choices: &[Chosen]) {
    let merged = (request.library.as_path(), request.source());
    // WHY: choices that cannot be kept still count for this import
    let _kept = scans.map(|scans| sin_engine::keep_choices(&scans, merged, choices));
}

fn choices_before(scans: Option<PathBuf>, request: &ScanRequest, scan: &Scan) -> Kept {
    let merged = (request.library.as_path(), request.source());
    let kept = |scans: PathBuf| sin_engine::kept_choices(&scans, merged, scan);
    scans.map(kept).unwrap_or_default()
}

fn scans_folder() -> Option<PathBuf> {
    cache_folder().map(|folder| sin_library::scans(&folder))
}

fn progress_to(post: &Post) -> impl Fn(Progress) + Sync {
    let post = post.clone();
    move |progress| post.send(Msg::Progress(progress))
}

fn scan_in_background(request: &ScanRequest, cancel: &Cancel, post: &Post) {
    post.send(Msg::LibrarySeen(seen(&request.library)));
    let end = match roots_of(request) {
        Err(failure) => ScanEnd::Failed(failure.to_string()),
        Ok(roots) => compared(request, &roots, (cancel, post))
            .map_or(ScanEnd::Cancelled, |scan| ScanEnd::Done(Box::new(scan))),
    };
    let before = if let ScanEnd::Done(scan) = &end {
        choices_before(scans_folder(), request, scan)
    } else {
        Kept::default()
    };
    post.send(Msg::ScanEnded(end));
    post.send(Msg::ChoicesFound(before));
    post.send(Msg::LibrarySeen(seen(&request.library)));
}

fn compared(
    request: &ScanRequest,
    roots: &sin_core::Roots,
    (cancel, post): (&Cancel, &Post),
) -> Result<Scan, Cancelled> {
    let options = ScanOptions {
        depth: request.depth,
        cache_folder: scans_folder(),
        decode: |bytes, path| picture::decode_at(bytes, path, picture::THUMB_SIDE),
        again: request.again,
        only: request.only().to_vec(),
    };
    let mut scan = sin_engine::scan(roots, &options, cancel, &progress_to(post))?;
    scan.keepsakes.known = sin_library::takeout::known(&request.library, &scan);
    Ok(scan)
}

fn absolve_in_background(
    request: &ScanRequest,
    jobs: &[sin_core::CopyJob],
    cancel: &Cancel,
    post: &Post,
) {
    let known = scans_folder().map(|scans| sin_engine::Rewritten::load(&scans)).unwrap_or_default();
    let keep: sin_engine::Keep<'_> =
        &|job, copy| sin_library::takeout::keep_details(&request.library, job, copy);
    let copies = (jobs, &known, keep);
    let outcomes = roots_of(request)
        .map(|roots| sin_engine::absolve(&roots, copies, cancel, &progress_to(post)))
        .unwrap_or_default();
    post.send(Msg::Absolved(outcomes));
}

/// Saves the report where it was asked for, if anywhere, and says whether
/// it could be.
fn save_report(path: Option<PathBuf>, found: Report<'_>, post: &Post) {
    let Some(path) = path else { return };
    let place = path.display();
    let told = match write_report_file(&path, found) {
        Ok(()) => format!("Saved the report as {place}."),
        Err(error) => format!("Could not save the report as {place}: {error}"),
    };
    post.send(tasks::Msg::Say(told));
}

/// What a report tells: what was found, what was to be done with it, and
/// how that went.
type Report<'a> = (&'a Scan, &'a [Action], Option<&'a [Outcome]>);

fn write_report_file(path: &Path, (scan, actions, outcomes): Report<'_>) -> Result<(), csv::Error> {
    File::create(path)
        .map_err(csv::Error::from)
        .and_then(|file| sin_engine::write_report(file, (scan, actions), outcomes))
}

#[cfg(test)]
mod tests {
    mod measuring;
    mod previewing;

    use std::sync::Arc;
    use std::sync::mpsc::{Receiver, channel};
    use std::time::Duration;

    use image::{ImageFormat, Rgb, RgbImage};
    use sin_core::{CopyJob, Doubt, Layout, Plan, Verdict};
    use sin_engine::{Phase, Scan};
    use tempfile::TempDir;

    use super::*;
    use crate::app;

    struct Rig {
        post: Post,
        inbox: Receiver<app::Msg>,
        library: TempDir,
        takeout: TempDir,
    }

    fn rig() -> Rig {
        let (outbox, inbox) = channel();
        let post = Post { outbox, ctx: eframe::egui::Context::default() };
        Rig {
            post,
            inbox,
            library: TempDir::new().expect("temp"),
            takeout: TempDir::new().expect("temp"),
        }
    }

    impl Rig {
        fn request(&self) -> ScanRequest {
            let folder = |temp: &TempDir| temp.path().to_path_buf();
            ScanRequest::new(folder(&self.library), folder(&self.takeout))
        }

        fn photo(&self, name: &str, shade: u8) {
            let image = RgbImage::from_pixel(8, 8, Rgb([shade, 1, 2]));
            let mut bytes = std::io::Cursor::new(Vec::new());
            image.write_to(&mut bytes, ImageFormat::Png).expect("encode");
            std::fs::write(self.takeout.path().join(name), bytes.into_inner()).expect("write");
        }

        fn messages(&self) -> impl Iterator<Item = Msg> + '_ {
            std::iter::from_fn(|| self.inbox.recv_timeout(Duration::from_secs(20)).ok())
                .filter_map(|msg| if let app::Msg::Merge(msg) = msg { Some(msg) } else { None })
        }

        fn next_end(&self) -> ScanEnd {
            self.messages()
                .find_map(|msg| if let Msg::ScanEnded(end) = msg { Some(end) } else { None })
                .expect("scan end")
        }

        fn scanned(&self) -> Box<Scan> {
            run(Cmd::Scan(self.request()), self.post.clone(), &mut Cancel::default());
            let ScanEnd::Done(scan) = self.next_end() else { panic!("scan should finish") };
            scan
        }

        fn next_absolved(&self) -> Vec<Outcome> {
            self.messages()
                .find_map(|msg| if let Msg::Absolved(done) = msg { Some(done) } else { None })
                .expect("absolved")
        }
    }

    fn jobs_of(scan: &Scan) -> Vec<CopyJob> {
        let plan =
            Plan::new(&scan.library, &scan.takeout, scan.judgements.clone(), Layout::YearDay);
        plan.actions(&sin_core::Decisions::new())
            .into_iter()
            .filter_map(|a| if let Action::Copy(job) = a { Some(job) } else { None })
            .collect()
    }

    /// The details of a photo that says only when it was taken: a header, a
    /// link to the details, and the date.
    fn dated() -> Vec<u8> {
        let parts: [&[u8]; 5] = [
            b"II*\0\x08\0\0\0",
            b"\x01\0\x69\x87\x04\0\x01\0\0\0\x1A\0\0\0\0\0\0\0",
            b"\x01\0\x03\x90\x02\0\x14\0\0\0\x2C\0\0\0\0\0\0\0",
            b"2024:03:15 10:20:30\0",
            b"\0\0",
        ];
        parts.concat()
    }

    /// A picture darkening to one side.
    fn picture_of(width: u32, darkens_right: bool) -> Vec<u8> {
        let shade = |x: u32| u8::try_from(x * 255 / width).unwrap_or(255);
        let image = RgbImage::from_fn(width, width / 2, |x, _| {
            Rgb([if darkens_right { 255 - shade(x) } else { shade(x) }; 3])
        });
        let mut bytes = std::io::Cursor::new(Vec::new());
        image.write_to(&mut bytes, ImageFormat::Jpeg).expect("encode");
        bytes.into_inner()
    }

    /// The JPEG with [`dated`] details.
    fn dated_jpeg(jpeg: &[u8]) -> Vec<u8> {
        let details = [b"Exif\0\0".as_slice(), &dated()].concat();
        let length = u16::try_from(details.len() + 2).expect("short").to_be_bytes();
        [&[0xFF, 0xD8, 0xFF, 0xE1], length.as_slice(), &details, &jpeg[2..]].concat()
    }

    #[test]
    fn a_raw_file_covers_its_own_jpeg_but_no_other_picture_of_its_second() {
        for (is_same, darkens_right) in [(true, true), (false, false)] {
            let rig = rig();
            let raw = [dated(), picture_of(320, true)].concat();
            std::fs::write(rig.library.path().join("a.nef"), raw).expect("write");
            let jpeg = dated_jpeg(&picture_of(160, darkens_right));
            std::fs::write(rig.takeout.path().join("a.jpg"), jpeg).expect("write");
            let scan = rig.scanned();
            let verdict = &scan.judgements[0].verdict;
            let is_covered = matches!(verdict, Verdict::Review { doubt: Doubt::Same, .. });
            let is_asked = matches!(verdict, Verdict::Review { doubt: Doubt::Burst, .. });
            assert_eq!((is_covered, is_asked), (is_same, !is_same), "{verdict:?}");
        }
    }

    #[test]
    fn a_scan_command_reports_the_scan_back_then_copies() {
        let rig = rig();
        rig.photo("a.png", 10);
        let mut cancel = Cancel::default();
        run(Cmd::Scan(rig.request()), rig.post.clone(), &mut cancel);
        let ScanEnd::Done(scan) = rig.next_end() else { panic!("scan should finish") };
        assert_eq!(scan.takeout.len(), 1);
        let jobs = jobs_of(&scan);
        run(
            Cmd::Absolve { request: rig.request(), jobs: jobs.clone() },
            rig.post.clone(),
            &mut cancel,
        );
        let outcomes = rig.next_absolved();
        assert!(outcomes.iter().all(|o| o.result.is_ok()) && outcomes.len() == jobs.len());
        assert!(rig.library.path().join(&jobs[0].to).exists());
    }

    #[test]
    fn a_scan_says_what_the_library_knows_of_the_photos_told_of() {
        let rig = rig();
        rig.photo("a.png", 10);
        std::fs::copy(rig.takeout.path().join("a.png"), rig.library.path().join("a.png"))
            .expect("the same photo");
        std::fs::write(rig.takeout.path().join("a.png.json"), br#"{"favorited":true}"#)
            .expect("write");
        for known in [false, true] {
            let scan = rig.scanned();
            let findings = crate::model::Findings::new(*scan, rig.request());
            assert_eq!(findings.gains.is_empty(), known);
            sin_library::takeout::keep(rig.library.path(), &findings.gains).expect("kept");
        }
    }

    #[test]
    fn a_scan_of_a_missing_folder_fails_with_a_reason() {
        let rig = rig();
        let missing = rig.library.path().join("missing");
        let request = ScanRequest { library: missing, ..rig.request() };
        scan_in_background(&request, &Cancel::default(), &rig.post);
        let ScanEnd::Failed(reason) = rig.next_end() else { panic!("scan should fail") };
        assert!(reason.contains("missing"));
    }

    #[test]
    fn a_cancelled_scan_says_so_and_does_not_poison_the_next() {
        let rig = rig();
        rig.photo("a.png", 10);
        let mut cancel = Cancel::default();
        run(Cmd::Cancel, rig.post.clone(), &mut cancel);
        assert!(cancel.is_requested());
        scan_in_background(&rig.request(), &cancel, &rig.post);
        assert!(matches!(rig.next_end(), ScanEnd::Cancelled));
        run(Cmd::Scan(rig.request()), rig.post.clone(), &mut cancel);
        assert!(matches!(rig.next_end(), ScanEnd::Done(_)));
    }

    #[test]
    fn absolving_without_reachable_folders_reports_nothing_copied() {
        let rig = rig();
        let request = ScanRequest { takeout: rig.takeout.path().join("missing"), ..rig.request() };
        absolve_in_background(&request, &[], &Cancel::default(), &rig.post);
        assert!(rig.next_absolved().is_empty());
    }

    #[test]
    fn progress_is_forwarded_to_the_model() {
        let rig = rig();
        progress_to(&rig.post)(Progress { phase: Phase::Copying, done: 3, total: 9 });
        let found =
            rig.messages().find_map(|m| if let Msg::Progress(p) = m { Some(p) } else { None });
        assert_eq!(found.map(|p| (p.done, p.total)), Some((3, 9)));
    }

    #[test]
    fn the_cache_lives_in_a_scans_folder() {
        assert!(scans_folder().is_none_or(|folder| folder.ends_with("scans")));
    }

    #[test]
    fn a_folder_picked_is_told_of_and_none_picked_is_not() {
        let rig = rig();
        picked(Side::Takeout, None, &rig.post);
        picked(Side::Library, Some("/photos".into()), &rig.post);
        let told = rig.messages().next().expect("told");
        assert!(matches!(told, Msg::Picked(Side::Library, path) if path == Path::new("/photos")));
    }

    #[test]
    fn the_zips_of_an_export_are_counted_when_one_is_chosen() {
        let rig = rig();
        let zip = rig.takeout.path().join("takeout-20250429T152021Z-001.zip");
        std::fs::write(&zip, b"").expect("write");
        std::fs::write(zip.with_file_name("takeout-20250429T152021Z-002.zip"), b"").expect("write");
        run(Cmd::CountParts(zip.clone()), rig.post.clone(), &mut Cancel::default());
        let told = rig.messages().next().expect("told");
        assert!(
            matches!(told, Msg::PartsCounted(path, parts) if path == zip && parts.zips.len() == 2)
        );
    }

    #[test]
    fn choices_kept_are_found_again_and_their_gains_told() {
        let rig = rig();
        rig.photo("a.png", 1);
        let scan = rig.scanned();
        let facts = &scan.takeout[0];
        let (path, choice) = (facts.path.clone(), sin_core::Choice::KeepOriginal);
        let left = [Chosen { path: path.clone(), content: facts.content, choice, beside: vec![] }];
        let scans = tempfile::tempdir().expect("temp");
        let folder = || Some(scans.path().to_path_buf());
        assert_eq!(choices_before(folder(), &rig.request(), &scan), Kept::default());
        keep_choices(folder(), &rig.request(), &left);
        let before = choices_before(folder(), &rig.request(), &scan);
        assert_eq!(before.decisions, sin_core::Decisions::from([(path, choice)]));
        run(Cmd::Weigh(Arc::new(*scan), Arc::default()), rig.post.clone(), &mut Cancel::default());
        assert!(rig.messages().any(|msg| matches!(msg, Msg::Weighed(_))));
    }

    #[test]
    fn a_report_is_saved_only_once_a_place_is_chosen_and_that_is_told() {
        let folder = tempfile::tempdir().expect("temp");
        let file = folder.path().join("report.csv");
        let (post, inbox) = crate::shell::tests::post();
        let save = |path| save_report(path, (&Scan::default(), &[], None), &post);
        save(None);
        assert!(!file.exists());
        save(Some(file.clone()));
        assert!(file.exists());
        save(Some(folder.path().join("no/such/dir.csv")));
        let told = inbox.try_iter().filter_map(|msg| match msg {
            crate::app::Msg::Tasks(tasks::Msg::Say(told)) => Some(told),
            _ => None,
        });
        let told: Vec<String> = told.collect();
        assert_eq!(told[0], format!("Saved the report as {}.", file.display()));
        assert!(told[1].starts_with("Could not save the report as "), "{told:?}");
        assert_eq!(told.len(), 2);
    }

    #[test]
    fn a_report_is_written_where_asked_and_a_bad_path_is_an_error() {
        let folder = TempDir::new().expect("temp");
        let file = folder.path().join("report.csv");
        write_report_file(&file, (&Scan::default(), &[], None)).expect("written");
        assert!(std::fs::read_to_string(&file).expect("read").starts_with("takeout,action"));
        let nowhere = folder.path().join("no/such/dir.csv");
        assert!(write_report_file(&nowhere, (&Scan::default(), &[], None)).is_err());
    }
}
