use eframe::egui::{self, ColorImage, TextureOptions};
use sin_catalog::Develop;
use sin_catalog::map::TileKey;
use sin_core::ContentHash;
use sin_imaging::picture::{LARGE_THUMB_SIDE, THUMB_SIDE};

use super::*;

fn look(path: &str, develop: Develop) -> Look {
    Look { path: path.into(), content: ContentHash::from_bytes([1; 32]), develop }
}

fn plain(path: &str) -> Look {
    look(path, Develop::default())
}

fn texture(ctx: &egui::Context) -> TextureHandle {
    ctx.load_texture("t", ColorImage::filled([1, 1], egui::Color32::RED), TextureOptions::LINEAR)
}

#[test]
fn missing_pictures_are_wanted_once_per_frame_and_failures_after_a_while() {
    let mut gallery = Gallery::default();
    let tile = Key::Tile(TileKey { z: 1, x: 0, y: 0 });
    assert!(gallery.get(&tile).is_none());
    assert_eq!(gallery.take_wanted(), std::slice::from_ref(&tile));
    assert_eq!(gallery.take_wanted(), Vec::<Key>::new());
    gallery.fail(tile.clone());
    assert_eq!(gallery.until_again(), Some(AGAIN));
    assert!(gallery.get(&tile).is_none() && gallery.has_failed(&tile));
    assert_eq!(gallery.take_wanted(), Vec::<Key>::new());
    gallery.tell_time(AGAIN);
    assert_eq!(gallery.until_again(), None, "it may be asked for now");
    assert!(gallery.get(&tile).is_none() && gallery.has_failed(&tile));
    assert_eq!(gallery.take_wanted(), std::slice::from_ref(&tile));
    gallery.fail(tile.clone());
    assert_eq!(gallery.until_again(), Some(2.0 * AGAIN), "waiting longer each time");
    gallery.insert(tile.clone(), texture(&egui::Context::default()));
    assert!(!gallery.has_failed(&tile) && gallery.holds(&tile));
    gallery.fail(tile.clone());
    let photo = Key::Thumb(plain("a.jpg"), THUMB_SIDE);
    gallery.fail(photo.clone());
    gallery.forget_photos();
    assert!(!gallery.has_failed(&photo) && gallery.has_failed(&tile), "only the photos");
    gallery.forget_tiles();
    assert!(!gallery.has_failed(&tile));
}

#[test]
fn old_pictures_make_way_for_new_ones() {
    let ctx = egui::Context::default();
    let mut gallery = Gallery::default();
    for at in 0..=KEEP[1] {
        let key = Key::Full(plain(&format!("{at}.jpg")), 1000);
        gallery.insert(key, texture(&ctx));
    }
    assert_eq!(gallery.len(), KEEP[1]);
    assert_eq!(gallery.latest.len(), KEEP[1], "nor is it looked for any more");
    gallery.insert(Key::Tile(TileKey { z: 1, x: 0, y: 0 }), texture(&ctx));
    gallery.forget_tiles();
    assert_eq!(gallery.len(), KEEP[1]);
    assert!(!gallery.is_empty());
}

#[test]
fn an_edited_photo_shows_its_last_picture_until_the_new_one_arrives() {
    let ctx = egui::Context::default();
    let mut gallery = Gallery::default();
    let before = Key::Thumb(plain("a.jpg"), THUMB_SIDE);
    let grey = Develop { saturation: -100, ..Develop::default() };
    let edited = Key::Thumb(look("a.jpg", grey), THUMB_SIDE);
    assert!(gallery.get(&edited).is_none());
    gallery.insert(before.clone(), texture(&ctx));
    assert!(gallery.get_with_key(&edited).is_some_and(|(key, _)| *key == before));
    assert!(gallery.get(&edited).is_some() && !gallery.holds(&edited), "the plain one stands in");
    assert_eq!(gallery.take_wanted().last(), Some(&edited), "while the edit is wanted");
    let other = Key::Full(plain("a.jpg"), 1000);
    assert!(gallery.get(&other).is_none(), "thumbnails do not stand in for full pictures");
    crowd_out(&mut gallery, &ctx);
    assert!(gallery.get(&edited).is_none(), "gone once evicted");
}

#[test]
fn as_many_are_kept_as_a_big_screen_draws() {
    let ctx = egui::Context::default();
    let mut gallery = Gallery::default();
    let thumb = |at: usize| Key::Thumb(plain(&format!("{at}.jpg")), THUMB_SIDE);
    for at in 0..KEEP[0] {
        assert!(gallery.get(&thumb(at)).is_none());
    }
    assert_eq!(gallery.take_wanted().len(), KEEP[0]);
    for at in 0..3 * KEEP[0] {
        gallery.insert(thumb(at), texture(&ctx));
    }
    assert_eq!(gallery.len(), 2 * KEEP[0], "twice what one frame drew");
    drop(gallery.take_wanted());
    gallery.insert(thumb(0), texture(&ctx));
    assert_eq!(gallery.len(), 2 * KEEP[0], "it shrinks back one picture at a time");
}

fn crowd_out(gallery: &mut Gallery, ctx: &egui::Context) {
    for at in 0..KEEP[0] {
        gallery.insert(Key::Thumb(plain(&format!("{at}.jpg")), THUMB_SIDE), texture(ctx));
    }
}

#[test]
fn a_moving_slider_leaves_the_photos_either_side_alone() {
    let ctx = egui::Context::default();
    let mut gallery = Gallery::default();
    let near = Key::Full(plain("b.jpg"), 1000);
    gallery.insert(near.clone(), texture(&ctx));
    for exposure in 0..40 {
        let edits = Develop { exposure, ..Develop::default() };
        gallery.insert(Key::Full(look("a.jpg", edits), 1000), texture(&ctx));
    }
    assert!(gallery.holds(&near));
    assert_eq!(gallery.len(), 1 + KEEP_OF_ONE);
}

#[test]
fn a_draft_is_as_large_as_there_is_time_to_draw() {
    let mut gallery = Gallery::default();
    assert_eq!(gallery.draft_side(1603, Some(30)), 1603, "not known to be slow");
    gallery.tell_pace([Some(100_000), None]);
    assert_eq!(gallery.draft_side(1603, Some(30)), 1603, "all of it");
    gallery.tell_pace([Some(30_000), None]);
    assert_eq!(gallery.draft_side(1600, Some(30)), 800);
    assert_eq!(gallery.draft_side(1600, None), 1600, "sharp whatever it takes");
    gallery.tell_pace([Some(1), None]);
    assert_eq!(gallery.draft_side(1600, Some(30)), 400, "never too small to judge by");
}

#[test]
fn a_big_tile_has_a_large_thumbnail_and_the_small_one_until_it_comes() {
    let ctx = egui::Context::default();
    let mut gallery = Gallery::default();
    let entry = crate::app::library::testing::entry("a.jpg", "2024:03:01 10:00:00");
    let side = |key: &Key| if let Key::Thumb(_, side) = key { *side } else { 0 };
    assert!(gallery.thumb(&entry, 200.0).is_none());
    let sides = |gallery: &Gallery| gallery.take_wanted().iter().map(side).collect::<Vec<_>>();
    assert_eq!(sides(&gallery), [THUMB_SIDE]);
    assert!(gallery.thumb(&entry, 400.0).is_none());
    assert_eq!(sides(&gallery), [LARGE_THUMB_SIDE, THUMB_SIDE]);
    gallery.insert(Key::thumb(&entry), texture(&ctx));
    assert!(gallery.thumb(&entry, 400.0).is_some());
    assert_eq!(sides(&gallery), [LARGE_THUMB_SIDE]);
    gallery.insert(Key::thumb_for(&entry, 400.0), texture(&ctx));
    gallery.forget_photos();
    assert!(gallery.is_empty(), "both kinds go");
}
