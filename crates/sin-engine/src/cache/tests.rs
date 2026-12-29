use sin_core::{
    Camera, Dimensions, Fraction, LiveId, LocalSecond, MediaKind, Person, Place, Said, Shot,
    VisualHash,
};

use super::record::Basics;
use super::*;

pub(super) fn item(name: &str, bytes: u64) -> Item {
    Item {
        relative: PathBuf::from(name),
        kind: MediaKind::Photo,
        folder: PathBuf::new(),
        bytes,
        modified: Some(Changed::from_nanos(1_700_000_000_250_000_000)),
        crc: 9,
    }
}

pub(super) fn known(name: &str) -> Facts {
    Facts {
        bytes: 4321,
        local: LocalSecond::parse_exif("2024:03:15 10:20:30"),
        fraction: Some(Fraction::from_thousandths(450)),
        shape: Dimensions::try_new(640, 480),
        camera: Camera::parse("TestCam"),
        visual: Some(VisualHash::from_bits(0xABCD)),
        place: Place::try_new(51.5, -0.12, Some(35.0)),
        utc: Some(UtcSecond::from_unix(1_710_498_030)),
        said: Some(Box::new(Said {
            stars: 3,
            tags: vec!["Paris".to_owned()],
            people: vec![Person { name: "Ann".to_owned(), area: Some([1, 2, 3, 4]) }],
            ..Said::default()
        })),
        shot: Some(Box::new(Shot {
            lens: Some("35mm".to_owned()),
            iso: Some(100),
            aperture: Some(2.8),
            exposure: Some(0.004),
            focal: Some(35.0),
            turned: true,
        })),
        clip: Some(ContentHash::from_bytes([6; 32])),
        cut_short: true,
        ..Facts::bare(PathBuf::from(name), MediaKind::Photo, ContentHash::from_bytes([5; 32]))
    }
}

fn saved(folder: &Path) -> PathBuf {
    let file = folder.join("scan");
    Cache::remembering(&[item("a.jpg", 4321)], &[known("a.jpg")]).save(&file).expect("save");
    file
}

#[test]
fn a_saved_scan_comes_back_with_every_remembered_fact() {
    let folder = tempfile::tempdir().expect("temp");
    let cache = Cache::load(Some(&saved(folder.path())));
    let found = cache.lookup(&item("a.jpg", 4321)).expect("hit");
    let wanted = known("a.jpg");
    assert_eq!(found.content, wanted.content);
    assert_eq!(found.bytes, wanted.bytes);
    assert_eq!((found.local, found.fraction), (wanted.local, wanted.fraction));
    assert_eq!(found.shape, wanted.shape);
    assert_eq!(found.camera, wanted.camera);
    assert_eq!(found.visual, wanted.visual);
    assert_eq!(found.place, wanted.place);
    assert_eq!((found.utc, found.path), (wanted.utc, wanted.path));
    assert_eq!(found.said, wanted.said);
    assert_eq!(found.shot, wanted.shot);
    assert_eq!((found.clip, found.cut_short), (wanted.clip, wanted.cut_short));
    assert!(!cache.lacks_details(&item("a.nef", 1)));
}

#[test]
fn a_changed_file_is_not_a_hit() {
    let folder = tempfile::tempdir().expect("temp");
    let cache = Cache::load(Some(&saved(folder.path())));
    assert!(cache.lookup(&item("a.jpg", 4322)).is_none());
    assert!(cache.lookup(&item("b.jpg", 4321)).is_none());
    let soon = Changed::from_nanos(1_700_000_000_250_000_001);
    let soon = Item { modified: Some(soon), ..item("a.jpg", 4321) };
    assert!(cache.lookup(&soon).is_none(), "changed within the same second");
    let touched = Item { modified: None, ..item("a.jpg", 4321) };
    assert!(cache.lookup(&touched).is_none());
    let recompressed = Item { crc: 10, ..item("a.jpg", 4321) };
    assert!(cache.lookup(&recompressed).is_none());
}

#[test]
fn a_missing_or_foreign_file_gives_an_empty_cache() {
    let folder = tempfile::tempdir().expect("temp");
    assert!(Cache::load(None).lookup(&item("a.jpg", 1)).is_none());
    assert!(Cache::load(Some(&folder.path().join("nope"))).lookup(&item("a.jpg", 1)).is_none());
    let junk = folder.path().join("junk");
    fs::write(&junk, b"definitely not postcard").expect("write");
    assert!(Cache::load(Some(&junk)).lookup(&item("a.jpg", 1)).is_none());
}

#[test]
fn a_scan_stored_by_another_version_is_ignored() {
    let folder = tempfile::tempdir().expect("temp");
    let file = folder.path().join("old");
    let stale = Stored {
        version: VERSION + 1,
        entries: vec![(key_of(&item("a.jpg", 4321)), record_of(&known("a.jpg")))],
    };
    fs::write(&file, postcard::to_stdvec(&stale).expect("encode")).expect("write");
    assert!(Cache::load(Some(&file)).lookup(&item("a.jpg", 4321)).is_none());
}

#[test]
fn a_live_photos_identifier_is_remembered() {
    let folder = tempfile::tempdir().expect("temp");
    let file = folder.path().join("scan");
    let id = LiveId::parse("8E7D0E6C-1B7E-4C8B-9E2A-1A2B3C4D5E6F");
    let live = Facts { live: id, ..known("a.jpg") };
    Cache::remembering(&[item("a.jpg", 4321)], &[live]).save(&file).expect("save");
    assert_eq!(Cache::load(Some(&file)).lookup(&item("a.jpg", 4321)).expect("hit").live, id);
}

#[test]
fn a_record_is_stored_as_its_fields_one_after_another() {
    let record = record_of(&known("a.jpg"));
    let Basics { content, local, shape, camera, visual, place, utc } = record.basics.clone();
    let flat = (
        content,
        local,
        shape,
        camera,
        visual,
        place,
        utc,
        &record.said,
        (record.live, record.fraction, &record.shot, record.clip, record.cut_short),
    );
    assert_eq!(postcard::to_stdvec(&record).ok(), postcard::to_stdvec(&flat).ok());
}

#[test]
fn a_guessed_clock_is_not_remembered() {
    let guessed = Facts { clock_guessed: true, ..known("clip.mp4") };
    assert_eq!(record_of(&guessed).basics.local, None);
    assert_eq!(record_of(&known("clip.mp4")).basics.local, Some(1_710_498_030));
}

#[test]
fn remembering_only_keeps_files_that_were_listed() {
    let cache = Cache::remembering(&[item("a.jpg", 1)], &[known("a.jpg"), known("ghost.jpg")]);
    assert!(cache.lookup(&item("a.jpg", 1)).is_some());
    assert!(cache.lookup(&item("ghost.jpg", 1)).is_none());
}

#[test]
fn a_file_moved_by_the_app_is_known_where_it_is_now() {
    let folder = tempfile::tempdir().expect("temp");
    let mut cache = Cache::load(Some(&saved(folder.path())));
    let to = |from: &str, to: &str| (PathBuf::from(from), PathBuf::from(to));
    assert!(!cache.moved(&[to("other.jpg", "b.jpg")]), "none of these was known");
    assert!(cache.moved(&[to("a.jpg", "2024/b.jpg"), to("b.jpg", "a.jpg")]));
    assert!(cache.lookup(&item("a.jpg", 4321)).is_none());
    let found = cache.lookup(&item("2024/b.jpg", 4321)).expect("hit");
    assert_eq!(found.content, known("a.jpg").content);
}

#[test]
fn a_part_read_alone_forgets_none_of_the_others() {
    let folder = tempfile::tempdir().expect("temp");
    let names = ["1.zip/a.jpg", "2.zip/a.jpg", "12.zip/a.jpg"];
    let all = Cache::remembering(
        &names.map(|name| item(name, 1)),
        &names.map(|name| Facts { bytes: 1, ..known(name) }),
    );
    let part = || Cache::remembering(&[item("1.zip/b.jpg", 1)], &[known("1.zip/b.jpg")]);
    let holds = |cache: &Cache| {
        ["1.zip/b.jpg", names[0], names[1], names[2]]
            .map(|name| cache.lookup(&item(name, 1)).is_some())
    };
    let only = [PathBuf::from("1.zip")];
    let both = part().beside(&all, &only).expect("to save");
    assert_eq!(holds(&both), [true, false, true, true]);
    let whole = part().beside(&all, &[]).expect("to save");
    assert_eq!(holds(&whole), [true, false, false, false]);
    let older = Cache { older: Some(12), ..Cache::load(Some(&saved(folder.path()))) };
    assert!(part().beside(&older, &only).is_none(), "left as it is");
    assert!(part().beside(&older, &[]).is_some());
}

#[test]
fn each_root_gets_its_own_cache_file() {
    let folder = Path::new("/cache");
    assert_ne!(file_for(folder, Path::new("/a")), file_for(folder, Path::new("/b")));
    assert_eq!(file_for(folder, Path::new("/a")), file_for(folder, Path::new("/a")));
}
