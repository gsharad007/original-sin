use std::time::Duration;

use image::{ImageFormat, Rgb, RgbImage};
use sin_catalog::Develop;
use sin_catalog::map::TileKey;
use sin_cloud::http::Failure;
use sin_core::{ContentHash, Facts, MediaKind};

use super::plan::plan;
use super::*;
use crate::shell::tests::Canned;

mod sharp;

fn png() -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    RgbImage::from_pixel(8, 6, Rgb([200, 10, 10]))
        .write_to(&mut bytes, ImageFormat::Png)
        .expect("png");
    bytes.into_inner()
}

fn look(path: impl Into<PathBuf>, content: ContentHash) -> Look {
    Look { path: path.into(), content, develop: Develop::default() }
}

fn thumb(path: impl Into<PathBuf>, content: ContentHash) -> Key {
    Key::Thumb(look(path, content), picture::THUMB_SIDE)
}

fn full(path: impl Into<PathBuf>, content: ContentHash) -> Key {
    Key::Full(look(path, content), 2560)
}

/// `a.png` with these edits.
fn edited(content: ContentHash, develop: Develop) -> Key {
    Key::Full(Look { develop, ..look("a.png", content) }, 2560)
}

/// Where what making thumbnails ahead tells goes, and where to hear it.
fn listener() -> (Tell, std::sync::mpsc::Receiver<Told>) {
    let (told, heard) = std::sync::mpsc::channel();
    let tell: Tell = Arc::new(move |news| {
        told.send(news).ok();
    });
    (tell, heard)
}

/// A loader whose network answers every request with a small picture,
/// and the context it draws into.
fn started(cache: Option<&Path>) -> (egui::Context, Loader) {
    let ctx = egui::Context::default();
    let loader = Loader::start(&ctx, cache.map(Path::to_path_buf), Canned::new(Ok(png())), "");
    (ctx, loader)
}

/// Photos in a folder, a loader keeping thumbnails in a cache, and what
/// making them ahead into `space` bytes of it tells.
struct Ahead {
    root: tempfile::TempDir,
    cache: tempfile::TempDir,
    ctx: egui::Context,
    loader: Loader,
    photos: Vec<(PathBuf, ContentHash)>,
    heard: std::sync::mpsc::Receiver<Told>,
}

fn making(root: &Path, photos: &[(PathBuf, ContentHash)], limit: u64) -> Making {
    let facts = |(path, content): &(PathBuf, ContentHash)| {
        Facts::bare(path.clone(), MediaKind::Photo, *content).into()
    };
    Making { root: root.into(), photos: photos.iter().map(facts).collect(), limit, large: false }
}

fn ahead(space: u64) -> Ahead {
    let (root, cache) = (tempfile::tempdir().expect("temp"), tempfile::tempdir().expect("temp"));
    let photos = photos_in(root.path());
    let (ctx, loader) = started(Some(cache.path()));
    let (tell, heard) = listener();
    loader.make_ahead(making(root.path(), &photos, space), tell);
    Ahead { root, cache, ctx, loader, photos, heard }
}

/// A folder holding one photo, `a.png`.
fn one_png() -> tempfile::TempDir {
    let root = tempfile::tempdir().expect("temp");
    std::fs::write(root.path().join("a.png"), png()).expect("photo");
    root
}

fn settle(loader: &mut Loader, gallery: &mut Gallery, ctx: &egui::Context, want: usize) {
    // WHY: a software graphics card shared by tests running together can be slow
    let deadline = crate::shell::clock::instant() + Duration::from_secs(90);
    while !loader.pending.is_empty() && crate::shell::clock::instant() < deadline {
        std::thread::sleep(Duration::from_millis(20));
        loader.deliver(gallery, ctx);
    }
    assert_eq!(gallery.len(), want);
}

#[test]
fn thumbnails_full_pictures_and_tiles_arrive_in_the_gallery() {
    let (root, cache) = (one_png(), tempfile::tempdir().expect("temp"));
    let (ctx, mut loader) = started(Some(cache.path()));
    let mut gallery = Gallery::default();
    let content = ContentHash::from_bytes([3; 32]);
    let keys = vec![
        thumb("a.png", content),
        full("a.png", content),
        Key::Tile(TileKey { z: 1, x: 0, y: 0 }),
        full("gone.png", content),
    ];
    loader.request(keys.clone(), Some(root.path()));
    loader.request(keys.clone(), Some(root.path()));
    settle(&mut loader, &mut gallery, &ctx, 3);
    assert!(gallery.has_failed(&keys[3]));
}

#[test]
fn a_worker_goes_on_until_no_one_takes_its_pictures() {
    let shared = Shared::new(None, (Canned::new(Ok(png())), ""), 0);
    let (shared, ctx) = (&shared, &egui::Context::default());
    let ask = |names: &[&str]| {
        let keys = names.iter().map(|name| full(*name, ContentHash::from_bytes([3; 32])));
        assert_eq!(shared.line().ask(keys.collect(), None).len(), 0);
        shared.ready.notify_all();
    };
    std::thread::scope(|scope| {
        let (sender, done) = channel();
        scope.spawn(move || work_on_photos(shared, (&sender, ctx)));
        ask(&["gone.png", "lost.png"]);
        assert!([done.recv(), done.recv()].iter().all(Result::is_ok), "both are handed over");
        drop(done);
        ask(&["last.png"]);
    });
}

/// A few photos written into `root`, with made-up contents.
fn photos_in(root: &Path) -> Vec<(PathBuf, ContentHash)> {
    (0..4_u8)
        .map(|at| {
            let name = format!("{at}.png");
            std::fs::write(root.join(&name), png()).expect("photo");
            (PathBuf::from(name), ContentHash::from_bytes([at + 10; 32]))
        })
        .collect()
}

/// All that making thumbnails ahead tells, up to what the cache holds once
/// they are made.
fn heard_until_made(heard: &std::sync::mpsc::Receiver<Told>) -> Vec<Told> {
    let mut all = Vec::new();
    while let Ok(news) = heard.recv_timeout(Duration::from_secs(90)) {
        all.push(news);
        if all.len() > 1 && matches!(news, Told::Usage(_)) {
            break;
        }
    }
    all
}

#[test]
fn thumbnails_are_made_ahead_into_the_cache_in_spare_time() {
    let Ahead { root, cache, ctx, loader, photos, heard } = ahead(u64::MAX);
    let (heard, made) = (heard_until_made(&heard), photos.len());
    assert_eq!(heard.first(), Some(&Told::Usage(thumbs::Usage::default())), "measured first");
    let counts: Vec<_> = (0..=made).map(|done| Told::Progress(done, made)).collect();
    assert_eq!(heard[1..=made + 1], counts, "then each counted, in order");
    assert!(matches!(heard.last(), Some(Told::Usage(usage)) if usage.files == made));
    assert_eq!(heard.len(), made + 3, "and nothing of screen-size copies: {heard:?}");
    assert!(photos.iter().all(|(_, c)| picture::thumbnail_file(cache.path(), *c).exists()));
    assert_eq!(loader.ahead(), None, "and none is left to make");
    let without = Loader::start(&ctx, None, Canned::new(Ok(png())), "");
    without.make_ahead(making(root.path(), &photos, u64::MAX), listener().0);
    assert_eq!(without.ahead(), None, "nowhere to keep them, so none are made");
}

/// Workers take them side by side, so either may be done last.
#[test]
fn what_screen_size_copies_take_is_told_even_if_a_thumbnail_is_done_last() {
    let (root, cache) = (one_png(), tempfile::tempdir().expect("temp"));
    let (_, loader) = started(Some(cache.path()));
    let (tell, heard) = listener();
    let content = ContentHash::from_bytes([5; 32]);
    let wanted = [false, true].map(|large| (PathBuf::from("a.png"), content, large));
    let mut taken = {
        let mut queue = loader.shared.line();
        let round = queue.ahead.restart();
        assert!(queue.ahead.fill(round, root.path().into(), wanted.into(), tell));
        [queue.ahead.take(2).expect("thumbnail"), queue.ahead.take(2).expect("copy")]
    };
    taken.reverse();
    for photo in &taken {
        super::make_ahead(&loader.shared, photo);
    }
    let news: Vec<Told> = heard.try_iter().collect();
    let told = news.iter().any(|told| matches!(told, Told::Large(held) if held.files == 1));
    assert!(told, "{news:?}");
}

/// Photos in an added folder are known by their full path.
#[test]
fn a_photo_on_a_disk_gone_is_shown_from_its_screen_size_copy() {
    let Ahead { root, cache, ctx, mut loader, photos, heard } = ahead(u64::MAX);
    drop(heard_until_made(&heard));
    let disk = tempfile::tempdir().expect("disk");
    let big = image::DynamicImage::new_rgb8(1200, 600);
    let photo = disk.path().join("away.jpg");
    std::fs::write(&photo, picture::encode_jpeg(&big, 80)).expect("photo");
    let content = ContentHash::from_bytes([77; 32]);
    let all = [photos, vec![(photo.clone(), content)]].concat();
    let large = |on| Making { large: on, ..making(root.path(), &all, u64::MAX) };
    let (tell, heard) = listener();
    loader.make_ahead(large(true), tell);
    let news = heard_until_made(&heard);
    assert!(news.contains(&Told::Progress(2, 2)), "its thumbnail and its copy: {news:?}");
    assert!(matches!(news[news.len() - 2], Told::Large(held) if held.files == 1), "{news:?}");
    drop(disk);
    let mut gallery = Gallery::default();
    let full = full(photo, content);
    loader.request(vec![full.clone()], Some(root.path()));
    settle(&mut loader, &mut gallery, &ctx, 1);
    assert_eq!(gallery.get(&full).expect("shown").resolution(), [1200, 600]);
    let (missing, _) = plan(cache.path(), &large(true));
    assert_eq!(missing.len(), 0, "nothing is asked of a disk that is not there");
    drop(plan(cache.path(), &large(false)));
    assert_eq!(previews::usage(cache.path()).files, 0, "none are kept once not asked for");
    assert!(previews::kept(cache.path(), content).is_some(), "but for the thumbnail");
}

#[test]
fn no_more_are_made_ahead_than_the_cache_has_room_for() {
    let Ahead { cache, loader, heard, .. } = ahead(0);
    let first = heard.recv_timeout(Duration::from_secs(90)).expect("usage");
    assert_eq!(first, Told::Usage(thumbs::Usage::default()));
    assert_eq!(heard.recv_timeout(Duration::from_secs(90)), Ok(Told::Progress(0, 0)));
    assert_eq!(loader.ahead(), None, "no room, so nothing to make");
    assert_eq!(thumbs::usage(cache.path()).files, 0);
}

#[test]
fn no_more_are_made_ahead_once_told_to_stop() {
    let (root, cache) = (tempfile::tempdir().expect("temp"), tempfile::tempdir().expect("temp"));
    let photos: Vec<_> = (0..300_u16)
        .map(|at| {
            let [low, high] = at.to_le_bytes();
            let mut content = [low; 32];
            content[0] = high;
            std::fs::write(root.path().join(format!("{at}.png")), png()).expect("photo");
            (PathBuf::from(format!("{at}.png")), ContentHash::from_bytes(content))
        })
        .collect();
    let (_ctx, loader) = started(Some(cache.path()));
    let (tell, heard) = listener();
    loader.make_ahead(making(root.path(), &photos, u64::MAX), tell);
    let begun = |news: &Told| matches!(news, Told::Progress(1.., _));
    assert!(heard.iter().any(|news| begun(&news)), "every worker goes on to the next");
    loader.stop_ahead();
    assert_eq!(loader.ahead(), None);
    std::thread::sleep(Duration::from_millis(300));
    let made = photos.iter().filter(|(_, c)| picture::thumbnail_file(cache.path(), *c).exists());
    assert!(made.count() < photos.len(), "the rest are not made");
}

#[test]
fn a_new_tile_server_starts_afresh_and_failed_tiles_are_marked() {
    let ctx = egui::Context::default();
    let mut loader =
        Loader::start(&ctx, None, Canned::new(Err(Failure::Network("offline".into()))), "");
    assert!(!loader.set_server(""));
    assert!(loader.set_server("https://t/{z}/{x}/{y}.png"));
    let mut gallery = Gallery::default();
    let tile = Key::Tile(TileKey { z: 2, x: 1, y: 1 });
    loader.request(vec![tile.clone()], None);
    settle(&mut loader, &mut gallery, &ctx, 0);
    assert!(gallery.has_failed(&tile));
}

#[test]
fn a_long_queue_drops_its_oldest_requests() {
    let (ctx, mut loader) = started(None);
    let content = ContentHash::from_bytes([4; 32]);
    let many = (0..QUEUE_LIMIT * 3).map(|at| thumb(format!("{at}.png"), content)).collect();
    loader.request(many, None);
    let left = loader.pending.len();
    assert!((QUEUE_LIMIT..QUEUE_LIMIT * 3).contains(&left), "{left} can not be asked for again");
    let mut gallery = Gallery::default();
    settle(&mut loader, &mut gallery, &ctx, 0);
}

#[test]
fn edited_pictures_reuse_the_decoded_photo_and_drop_stale_requests() {
    let root = one_png();
    let ((ctx, mut loader), mut gallery) = (started(None), Gallery::default());
    let content = ContentHash::from_bytes([5; 32]);
    let full = |exposure| edited(content, Develop { exposure, ..Develop::default() });
    loader.request(vec![full(0)], Some(root.path()));
    settle(&mut loader, &mut gallery, &ctx, 1);
    std::fs::remove_file(root.path().join("a.png")).expect("remove");
    loader.request((1..40).map(full).collect(), Some(root.path()));
    assert!(loader.pending.len() < 39, "older slider positions give way to newer ones");
    loader.request(vec![full(50)], Some(root.path()));
    let wanted = full(50);
    until(&mut loader, &mut gallery, &ctx, |g| g.holds(&wanted) || g.has_failed(&wanted));
    assert!(gallery.holds(&wanted), "drawn from the decoded photo, not the file");
}

fn until(
    loader: &mut Loader,
    gallery: &mut Gallery,
    ctx: &egui::Context,
    done: impl Fn(&Gallery) -> bool,
) {
    // WHY: a software graphics card shared by tests running together can be slow
    let deadline = crate::shell::clock::instant() + Duration::from_secs(90);
    while !done(gallery) && crate::shell::clock::instant() < deadline {
        std::thread::sleep(Duration::from_millis(20));
        loader.deliver(gallery, ctx);
    }
}

/// The card the loader finds when software renderers may draw too, if any.
fn card_found(loader: &mut Loader) -> Option<String> {
    let (said, heard) = std::sync::mpsc::channel();
    loader.find_card(Some("any".into()), move |name| {
        said.send(name).ok();
    });
    let name = heard.recv_timeout(Duration::from_secs(30)).ok();
    assert!(name.is_some() || std::env::var_os("SIN_REQUIRE_GPU").is_none(), "no card");
    name
}

/// Run with the other checks that open a card, in `card`.
pub(super) fn edits_are_timed_on_the_card_when_there_is_one() {
    let root = one_png();
    let ((ctx, mut loader), mut gallery) = (started(None), Gallery::default());
    let Some(name) = card_found(&mut loader) else { return };
    assert_ne!(name, "");
    let content = ContentHash::from_bytes([6; 32]);
    let develop = Develop { exposure: 40, ..Develop::default() };
    let wanted = edited(content, develop);
    loader.request(vec![wanted.clone()], Some(root.path()));
    until(&mut loader, &mut gallery, &ctx, |g| g.holds(&wanted) || g.has_failed(&wanted));
    assert!(gallery.holds(&wanted));
    assert_eq!(loader.shared.card.kept(), 1, "drawn from a copy kept on the card");
    assert!(loader.shared.card.faster()[0].is_some(), "and timed against the CPU");
}

/// Whether these colours can be used, once they are worked out.
fn chosen(loader: &mut Loader, colours: &Colours) -> Option<Result<(), String>> {
    let ctx = egui::Context::default();
    (0..4500).find_map(|_| {
        std::thread::sleep(Duration::from_millis(20));
        loader.set_colours(colours, &ctx)
    })
}

#[cfg(unix)]
#[test]
fn a_profile_slow_to_read_does_not_hold_up_the_window() {
    let (ctx, mut loader) = started(None);
    let folder = tempfile::tempdir().expect("temp");
    let pipe = folder.path().join("slow.icc");
    assert!(std::process::Command::new("mkfifo").arg(&pipe).status().expect("run").success());
    let slow = Colours::Profile(pipe.clone());
    assert_eq!(loader.set_colours(&slow, &ctx), None, "no one has written into the pipe yet");
    std::fs::write(&pipe, b"not a profile").expect("write");
    assert!(matches!(chosen(&mut loader, &slow), Some(Err(_))));
}

#[test]
fn photos_are_shown_in_the_screens_colours_and_tiles_as_they_came() {
    let (root, cache) = (one_png(), tempfile::tempdir().expect("temp"));
    let (ctx, mut loader) = started(Some(cache.path()));
    assert_eq!(chosen(&mut loader, &Colours::Wide), Some(Ok(())));
    let mut gallery = Gallery::default();
    let content = ContentHash::from_bytes([4; 32]);
    let photo = full("a.png", content);
    let tile = Key::Tile(TileKey { z: 1, x: 0, y: 0 });
    loader.request(vec![photo.clone(), tile.clone()], Some(root.path()));
    settle(&mut loader, &mut gallery, &ctx, 2);
    let red = |key: &Key| {
        let picture = RgbaImage::from_pixel(1, 1, image::Rgba([255, 0, 0, 255]));
        shown(&loader.shared, key, picture).get_pixel(0, 0).0
    };
    let [r, g, _, _] = red(&photo);
    assert!(r < 255 && g > 0, "sRGB red is less red on a wide screen");
    assert_eq!(red(&tile), [255, 0, 0, 255], "map tiles are left alone");
    gallery.forget_photos();
    assert!(!gallery.holds(&photo) && gallery.holds(&tile));
}

#[test]
fn a_profile_that_cannot_be_read_says_why() {
    let (_, mut loader) = started(None);
    assert_eq!(
        loader.set_colours(&Colours::Standard, &egui::Context::default()),
        None,
        "already so"
    );
    let folder = tempfile::tempdir().expect("temp");
    let missing = folder.path().join("gone.icc");
    assert!(matches!(chosen(&mut loader, &Colours::Profile(missing)), Some(Err(_))));
    let junk = folder.path().join("junk.icc");
    std::fs::write(&junk, b"not a profile").expect("junk");
    let why = chosen(&mut loader, &Colours::Profile(junk)).and_then(Result::err);
    assert!(why.is_some_and(|why| why.contains("cannot be read")));
    let real = folder.path().join("p3.icc");
    std::fs::write(&real, moxcms::ColorProfile::new_display_p3().encode().expect("p3"))
        .expect("icc");
    assert_eq!(chosen(&mut loader, &Colours::Profile(real.clone())), Some(Ok(())));
    assert_eq!(
        loader.set_colours(&Colours::Profile(real), &egui::Context::default()),
        None,
        "already so"
    );
    assert_eq!(chosen(&mut loader, &Colours::Standard), Some(Ok(())));
}

#[test]
fn a_loader_let_go_of_leaves_the_card_alone() {
    let (_ctx, mut loader) = started(None);
    let (told, heard) = std::sync::mpsc::channel::<String>();
    loader.find_card(Some("off".into()), move |name| {
        told.send(name).ok();
    });
    let shared = Arc::clone(&loader.shared);
    drop(loader);
    assert!(
        heard.try_recv().is_err_and(|gone| gone == std::sync::mpsc::TryRecvError::Disconnected)
    );
    shared.card.find(Some(true));
    assert!(shared.card.name().is_none(), "not even looked for");
}

#[test]
fn pictures_that_arrive_together_are_spread_over_frames() {
    let (ctx, mut loader) = started(None);
    let (sender, done) = channel();
    loader.done = done;
    let mut gallery = Gallery::default();
    let side = 1600;
    for x in 0..5 {
        let picture = ColorImage::filled([side, side], egui::Color32::RED);
        let key = Key::Tile(TileKey { z: 3, x, y: 0 });
        loader.pending.insert(key.clone());
        sender.send((key, Some(picture))).expect("sent");
    }
    let mut frame = || {
        loader.deliver(&mut gallery, &ctx);
        gallery.len()
    };
    let each = PIXELS_A_FRAME / (side * side);
    assert_eq!([frame(), frame(), frame(), frame()], [each, 2 * each, 3 * each, 4 * each]);
    assert_eq!((frame(), loader.pending.len()), (5, 0));
}

/// A map server that never answers.
struct Silent;

impl Transport for Silent {
    fn fetch(&self, _: &sin_cloud::http::Request) -> Result<Vec<u8>, Failure> {
        loop {
            std::thread::park();
        }
    }
}

#[test]
fn a_map_server_that_never_answers_holds_up_no_photo() {
    let root = one_png();
    let ctx = egui::Context::default();
    let mut loader =
        Loader::start(&ctx, None, Arc::new(Silent), "https://tiles.example/{z}/{x}/{y}");
    let tiles = (0..40).map(|x| Key::Tile(TileKey { z: 6, x, y: 0 })).collect();
    loader.request(tiles, Some(root.path()));
    let content = ContentHash::from_bytes([5; 32]);
    let photo = thumb("a.png", content);
    loader.request(vec![photo.clone()], Some(root.path()));
    let mut gallery = Gallery::default();
    let came = (0..4500).any(|_| {
        std::thread::sleep(Duration::from_millis(20));
        loader.deliver(&mut gallery, &ctx);
        gallery.holds(&photo)
    });
    assert!(came);
}
