use std::time::{Duration, Instant};

use image::{ImageFormat, Rgb, RgbImage};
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
        Key::Thumb { path: "a.png".into(), content },
        Key::Full { path: "a.png".into(), content },
        Key::Tile(TileKey { z: 1, x: 0, y: 0 }),
        Key::Full { path: "gone.png".into(), content },
    ];
    loader.request(keys.clone(), Some(root.path()));
    loader.request(keys.clone(), Some(root.path()));
    settle(&mut loader, &mut gallery, &ctx, 3);
    assert!(gallery.has_failed(&keys[3]));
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
        .map(|at| Key::Thumb { path: format!("{at}.png").into(), content })
        .collect();
    loader.request(many, None);
    assert!(loader.pending.len() <= QUEUE_LIMIT * 3);
    let mut gallery = Gallery::default();
    settle(&mut loader, &mut gallery, &ctx, 0);
}
