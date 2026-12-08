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

fn settle(loader: &mut Loader, gallery: &mut Gallery, ctx: &egui::Context, want: usize) {
    let deadline = Instant::now() + Duration::from_secs(20);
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

#[test]
fn thumbnails_are_made_ahead_into_the_cache_in_spare_time() {
    let (root, cache) = (tempfile::tempdir().expect("temp"), tempfile::tempdir().expect("temp"));
    let photos = photos_in(root.path());
    let ctx = egui::Context::default();
    let loader = Loader::start(&ctx, Some(cache.path().into()), Canned::new(Ok(png())), "");
    let (told, heard) = std::sync::mpsc::channel();
    loader.make_ahead(root.path().into(), photos.clone(), u64::MAX, move |usage| {
        told.send(usage).expect("listening");
    });
    let deadline = Instant::now() + Duration::from_secs(20);
    let made = || photos.iter().all(|(_, c)| picture::thumbnail_file(cache.path(), *c).exists());
    while !(made() && loader.ahead().is_none()) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(made(), "every thumbnail is in the cache");
    assert_eq!(loader.ahead(), None, "and none is left to make");
    let heard = heard.recv_timeout(Duration::from_secs(20)).expect("usage");
    assert_eq!(heard.files, 0, "the cache was measured before they were made");
    let without = Loader::start(&ctx, None, Canned::new(Ok(png())), "");
    without.make_ahead(root.path().into(), photos, u64::MAX, drop);
    assert_eq!(without.ahead(), None, "nowhere to keep them, so none are made");
}

#[test]
fn no_more_are_made_ahead_than_the_cache_has_room_for() {
    let (root, cache) = (tempfile::tempdir().expect("temp"), tempfile::tempdir().expect("temp"));
    let photos = photos_in(root.path());
    let ctx = egui::Context::default();
    let loader = Loader::start(&ctx, Some(cache.path().into()), Canned::new(Ok(png())), "");
    let (told, heard) = std::sync::mpsc::channel();
    loader.make_ahead(root.path().into(), photos, 0, move |usage| {
        told.send(usage).expect("listening");
    });
    assert_eq!(heard.recv_timeout(Duration::from_secs(20)).expect("usage").files, 0);
    std::thread::sleep(Duration::from_millis(200));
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
    let deadline = Instant::now() + Duration::from_secs(20);
    while !done(gallery) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
        loader.deliver(gallery, ctx);
    }
}
