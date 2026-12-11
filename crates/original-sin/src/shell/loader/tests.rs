use std::time::{Duration, Instant};

use image::{ImageFormat, Rgb, RgbImage};
use sin_catalog::Develop;
use sin_catalog::map::TileKey;
use sin_cloud::http::Failure;
use sin_core::ContentHash;

use super::*;
use crate::shell::tests::Canned;

fn png() -> Vec<u8> {
    let mut bytes = std::io::Cursor::new(Vec::new());
    RgbImage::from_pixel(8, 6, Rgb([200, 10, 10]))
        .write_to(&mut bytes, ImageFormat::Png)
        .expect("png");
    bytes.into_inner()
}

/// Where what making thumbnails ahead tells goes, and where to hear it.
fn listener() -> (Tell, std::sync::mpsc::Receiver<Told>) {
    let (told, heard) = std::sync::mpsc::channel();
    let tell: Tell = Arc::new(move |news| {
        told.send(news).ok();
    });
    (tell, heard)
}

fn settle(loader: &mut Loader, gallery: &mut Gallery, ctx: &egui::Context, want: usize) {
    // Generous, as a software card shared by tests running together can be slow;
    // the wait ends as soon as the photo comes.
    let deadline = Instant::now() + Duration::from_secs(90);
    while !loader.pending.is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
        loader.deliver(gallery, ctx);
    }
    assert_eq!(gallery.len(), want);
}

#[test]
fn thumbnails_full_pictures_and_tiles_arrive_in_the_gallery() {
    let (root, cache) = (tempfile::tempdir().expect("temp"), tempfile::tempdir().expect("temp"));
    std::fs::write(root.path().join("a.png"), png()).expect("photo");
    let ctx = egui::Context::default();
    let mut loader = Loader::start(&ctx, Some(cache.path().into()), Canned::new(Ok(png())), "");
    let mut gallery = Gallery::default();
    let content = ContentHash::from_bytes([3; 32]);
    let keys = vec![
        Key::Thumb { path: "a.png".into(), content, develop: Develop::default() },
        Key::Full { path: "a.png".into(), content, develop: Develop::default() },
        Key::Tile(TileKey { z: 1, x: 0, y: 0 }),
        Key::Full { path: "gone.png".into(), content, develop: Develop::default() },
    ];
    loader.request(keys.clone(), Some(root.path()));
    loader.request(keys.clone(), Some(root.path()));
    settle(&mut loader, &mut gallery, &ctx, 3);
    assert!(gallery.has_failed(&keys[3]));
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
    let (root, cache) = (tempfile::tempdir().expect("temp"), tempfile::tempdir().expect("temp"));
    let photos = photos_in(root.path());
    let ctx = egui::Context::default();
    let loader = Loader::start(&ctx, Some(cache.path().into()), Canned::new(Ok(png())), "");
    let (tell, heard) = listener();
    loader.make_ahead(root.path().into(), photos.clone(), u64::MAX, tell);
    let (heard, made) = (heard_until_made(&heard), photos.len());
    assert_eq!(heard.first(), Some(&Told::Usage(thumbs::Usage::default())), "measured first");
    let counts: Vec<_> = (0..=made).map(|done| Told::Progress(done, made)).collect();
    assert_eq!(heard[1..=made + 1], counts, "then each counted, in order");
    assert!(matches!(heard.last(), Some(Told::Usage(usage)) if usage.files == made));
    assert!(photos.iter().all(|(_, c)| picture::thumbnail_file(cache.path(), *c).exists()));
    assert_eq!(loader.ahead(), None, "and none is left to make");
    let without = Loader::start(&ctx, None, Canned::new(Ok(png())), "");
    without.make_ahead(root.path().into(), photos, u64::MAX, listener().0);
    assert_eq!(without.ahead(), None, "nowhere to keep them, so none are made");
}

#[test]
fn no_more_are_made_ahead_than_the_cache_has_room_for() {
    let (root, cache) = (tempfile::tempdir().expect("temp"), tempfile::tempdir().expect("temp"));
    let photos = photos_in(root.path());
    let ctx = egui::Context::default();
    let loader = Loader::start(&ctx, Some(cache.path().into()), Canned::new(Ok(png())), "");
    let (tell, heard) = listener();
    loader.make_ahead(root.path().into(), photos, 0, tell);
    let first = heard.recv_timeout(Duration::from_secs(90)).expect("usage");
    assert_eq!(first, Told::Usage(thumbs::Usage::default()));
    assert_eq!(heard.recv_timeout(Duration::from_secs(90)), Ok(Told::Progress(0, 0)));
    assert_eq!(loader.ahead(), None, "no room, so nothing to make");
    assert_eq!(thumbs::usage(cache.path()).files, 0);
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
    let ctx = egui::Context::default();
    let mut loader = Loader::start(&ctx, None, Canned::new(Ok(png())), "");
    let content = ContentHash::from_bytes([4; 32]);
    let many = (0..QUEUE_LIMIT * 3)
        .map(|at| Key::Thumb {
            path: format!("{at}.png").into(),
            content,
            develop: Develop::default(),
        })
        .collect();
    loader.request(many, None);
    assert!(loader.pending.len() <= QUEUE_LIMIT * 3);
    let mut gallery = Gallery::default();
    settle(&mut loader, &mut gallery, &ctx, 0);
}

#[test]
fn edited_pictures_reuse_the_decoded_photo_and_drop_stale_requests() {
    let root = tempfile::tempdir().expect("temp");
    std::fs::write(root.path().join("a.png"), png()).expect("photo");
    let ctx = egui::Context::default();
    let (mut loader, mut gallery) =
        (Loader::start(&ctx, None, Canned::new(Ok(png())), ""), Gallery::default());
    let content = ContentHash::from_bytes([5; 32]);
    let full = |exposure| Key::Full {
        path: "a.png".into(),
        content,
        develop: Develop { exposure, ..Develop::default() },
    };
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
    // Generous, as a software card shared by tests running together can be slow;
    // the wait ends as soon as the photo comes.
    let deadline = Instant::now() + Duration::from_secs(90);
    while !done(gallery) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
        loader.deliver(gallery, ctx);
    }
}

/// The card the loader finds when software renderers may draw too, if any.
fn card_found(loader: &Loader) -> Option<String> {
    let (said, heard) = std::sync::mpsc::channel();
    loader.find_card(Some("any".into()), move |name| {
        said.send(name).ok();
    });
    let name = heard.recv_timeout(Duration::from_secs(30)).ok();
    assert!(name.is_some() || std::env::var_os("SIN_REQUIRE_GPU").is_none(), "no card");
    name
}

#[test]
fn edits_are_timed_on_the_card_when_there_is_one() {
    let root = tempfile::tempdir().expect("temp");
    std::fs::write(root.path().join("a.png"), png()).expect("photo");
    let ctx = egui::Context::default();
    let (mut loader, mut gallery) =
        (Loader::start(&ctx, None, Canned::new(Ok(png())), ""), Gallery::default());
    let Some(name) = card_found(&loader) else { return };
    assert_ne!(name, "");
    let content = ContentHash::from_bytes([6; 32]);
    let develop = Develop { exposure: 40, ..Develop::default() };
    let wanted = Key::Full { path: "a.png".into(), content, develop };
    loader.request(vec![wanted.clone()], Some(root.path()));
    until(&mut loader, &mut gallery, &ctx, |g| g.holds(&wanted) || g.has_failed(&wanted));
    assert!(gallery.holds(&wanted));
    assert_eq!(loader.shared.card.kept(), 1, "drawn from a copy kept on the card");
    assert!(loader.shared.card.faster()[0].is_some(), "and timed against the CPU");
}

#[test]
fn photos_are_shown_in_the_screens_colours_and_tiles_as_they_came() {
    let (root, cache) = (tempfile::tempdir().expect("temp"), tempfile::tempdir().expect("temp"));
    std::fs::write(root.path().join("a.png"), png()).expect("photo");
    let ctx = egui::Context::default();
    let mut loader = Loader::start(&ctx, Some(cache.path().into()), Canned::new(Ok(png())), "");
    assert_eq!(loader.set_colours(&Colours::Wide), Some(Ok(())));
    let mut gallery = Gallery::default();
    let content = ContentHash::from_bytes([4; 32]);
    let photo = Key::Full { path: "a.png".into(), content, develop: Develop::default() };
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
    let ctx = egui::Context::default();
    let mut loader = Loader::start(&ctx, None, Canned::new(Ok(png())), "");
    assert_eq!(loader.set_colours(&Colours::Standard), None, "already so");
    let folder = tempfile::tempdir().expect("temp");
    let missing = folder.path().join("gone.icc");
    assert!(matches!(loader.set_colours(&Colours::Profile(missing)), Some(Err(_))));
    let junk = folder.path().join("junk.icc");
    std::fs::write(&junk, b"not a profile").expect("junk");
    let why = loader.set_colours(&Colours::Profile(junk)).and_then(Result::err);
    assert!(why.is_some_and(|why| why.contains("cannot be read")));
    let real = folder.path().join("p3.icc");
    std::fs::write(&real, moxcms::ColorProfile::new_display_p3().encode().expect("p3"))
        .expect("icc");
    assert_eq!(loader.set_colours(&Colours::Profile(real.clone())), Some(Ok(())));
    assert_eq!(loader.set_colours(&Colours::Profile(real)), None, "already so");
    assert_eq!(loader.set_colours(&Colours::Standard), Some(Ok(())));
}
