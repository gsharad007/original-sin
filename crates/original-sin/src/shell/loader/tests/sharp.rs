//! Photos drawn at just the size asked for, their pieces at their own size,
//! and what is not worth drawing any more.

use std::cell::Cell;

use image::DynamicImage;
use sin_catalog::develop::Crop;
use sin_imaging::develop::Part;

use super::super::queue::Queue;
use super::*;

/// A photo whose every pixel says where in it it is.
fn chart(width: u32, height: u32) -> RgbImage {
    let low = |at: u32| u8::try_from(at % 256).expect("low");
    let high = |at: u32| u8::try_from(at / 256).expect("high");
    RgbImage::from_fn(width, height, |x, y| Rgb([low(x), low(y), high(x) * 16 + high(y)]))
}

fn the_next(loader: &mut Loader) -> Finished {
    let next = (0..4500).find_map(|_| {
        std::thread::sleep(Duration::from_millis(20));
        loader.next_finished(&mut 0)
    });
    next.expect("a picture")
}

#[test]
fn pieces_of_a_photo_are_cut_from_it_at_its_own_size() {
    let root = tempfile::tempdir().expect("temp");
    let photo = chart(4000, 1100);
    photo.save(root.path().join("a.png")).expect("photo");
    let (_ctx, mut loader) = started(None);
    let content = ContentHash::from_bytes([9; 32]);
    let right = Crop::new(0.5, 0.0, 1.0, 1.0);
    let develop = Develop { crop: right, ..Develop::default() };
    let look = Look { develop, ..look("a.png", content) };
    for (from, size) in
        [((0, 0), (1028, 1028)), ((1020, 0), (980, 1028)), ((1020, 1020), (980, 80))]
    {
        let key = Key::Part(look.clone(), Part { corner: from, size });
        loader.request(vec![key.clone()], Some(root.path()));
        let (made, image) = the_next(&mut loader);
        let image = image.expect("a piece");
        let sides = <[u32; 2]>::from(size).map(|side| usize::try_from(side).expect("a side"));
        assert_eq!((made, image.resolution()), (key, sides));
        let there = photo.get_pixel(2000 + from.0 + 5, from.1 + 7).0;
        let [r, g, b, _] = image[(5, 7)].to_array();
        assert_eq!([r, g, b], there, "the piece at {from:?}, with the photo's edits");
    }
    let beyond = Part { corner: (2044, 0), size: (1028, 1028) };
    loader.request(vec![Key::Part(look, beyond)], Some(root.path()));
    assert!(the_next(&mut loader).1.is_none(), "there is no such piece");
}

fn queued(keys: Vec<Key>) -> Queue {
    let mut queue = Queue::default();
    assert_eq!(queue.ask(keys, None).len(), 0);
    queue
}

/// The photo with only its exposure changed.
fn exposed(exposure: i8) -> Key {
    edited(ContentHash::from_bytes([5; 32]), Develop { exposure, ..Develop::default() })
}

#[test]
fn a_photo_is_drawn_by_one_worker_at_a_time() {
    let (content, draft) = (ContentHash::from_bytes([5; 32]), exposed);
    let mut queue = queued(vec![full("b.png", content), draft(1)]);
    let taken = queue.take().expect("the newest").key;
    assert_eq!(taken, draft(1));
    assert_eq!(queue.ask(vec![draft(2)], None).len(), 0);
    assert_eq!(queue.take().map(|job| job.key), Some(full("b.png", content)));
    assert!(queue.take().is_none(), "the photo is still being drawn as it was");
    queue.done(&taken);
    assert_eq!(queue.take().map(|job| job.key), Some(draft(2)));
}

#[test]
fn what_is_no_longer_on_screen_is_not_drawn() {
    let content = ContentHash::from_bytes([5; 32]);
    let part = |corner| Key::Part(look("a.png", content), Part { corner, size: (9, 9) });
    let all = [thumb("c.png", content), full("b.png", content), full("a.png", content)];
    let pieces = [part((0, 0)), part((1, 0))];
    let mut queue = queued([&all[..], &pieces].concat());
    let dropped = queue.keep(&[full("a.png", content), part((1, 0))]);
    let dropped: Vec<Key> = dropped.into_iter().map(|job| job.key).collect();
    assert_eq!(dropped, [full("b.png", content), part((0, 0))]);
    assert_eq!((queue.asked.len(), queue.parts.len()), (2, 1), "a thumbnail is kept for later");
}

#[test]
fn a_newer_wish_for_a_photo_takes_the_place_of_the_older() {
    let (content, draft) = (ContentHash::from_bytes([5; 32]), exposed);
    let mut queue = queued(vec![draft(1), full("b.png", content)]);
    assert_eq!(queue.ask(vec![full("b.png", content)], None).len(), 0, "it is the same");
    let dropped = queue.ask(vec![draft(2)], None);
    assert_eq!(dropped.into_iter().map(|job| job.key).collect::<Vec<_>>(), [draft(1)]);
}

#[test]
fn only_so_many_wait_and_the_oldest_makes_way() {
    let content = ContentHash::from_bytes([5; 32]);
    let some = |range: std::ops::Range<usize>| -> Vec<Key> {
        range.map(|at| thumb(format!("{at}.png"), content)).collect()
    };
    let mut queue = queued(some(0..QUEUE_LIMIT));
    let dropped = queue.ask(some(QUEUE_LIMIT..QUEUE_LIMIT + 1), None);
    assert_eq!(dropped.into_iter().map(|job| job.key).collect::<Vec<_>>(), some(0..1));
}

#[test]
fn a_small_thumbnail_is_made_before_the_large_ones() {
    let content = ContentHash::from_bytes([5; 32]);
    let large = |path: &str| Key::Thumb(look(path, content), picture::LARGE_THUMB_SIDE);
    let keys = vec![large("a.png"), thumb("a.png", content), large("b.png")];
    let mut queue = queued([keys, vec![thumb("b.png", content)]].concat());
    let order: Vec<Key> = std::iter::from_fn(|| queue.take()).map(|job| job.key).collect();
    let small = [thumb("b.png", content), thumb("a.png", content)];
    assert_eq!(order, [&small[..], &[large("b.png"), large("a.png")]].concat());
}

#[test]
fn a_photo_is_decoded_once_and_scaled_to_the_size_asked_for() {
    let bases = Bases::default();
    let decoded = Cell::new(0);
    let decode = |_| {
        decoded.set(decoded.get() + 1);
        Some(DynamicImage::new_rgb8(3000, 1500))
    };
    let content = ContentHash::from_bytes([5; 32]);
    let look = look("a.png", content);
    let size = |look: &Look, side| {
        let picture = bases.fitted((look, side), decode).expect("a picture");
        (picture.width(), picture.height())
    };
    assert_eq!(size(&look, 1200), (1200, 600));
    assert_eq!(size(&look, 600), (600, 300));
    assert_eq!(size(&look, 2000), (2000, 1000));
    assert_eq!(decoded.get(), 1, "a little larger is there already");
    assert_eq!(size(&look, 5000), (3000, 1500), "there is no more of it");
    assert_eq!(decoded.get(), 2);
    let half = Crop::new(0.0, 0.0, 0.5, 1.0);
    let cropped = Look { develop: Develop { crop: half, ..Develop::default() }, ..look };
    assert_eq!(size(&cropped, 750), (1500, 750), "for the part shown to fill it");
    let other = super::look("b.png", content);
    assert_eq!(size(&other, 100), (100, 50));
    assert_eq!(decoded.get(), 3);
}

#[test]
fn the_photos_kept_decoded_take_only_so_much_memory() {
    let bases = Bases::default();
    let content = ContentHash::from_bytes([5; 32]);
    let decoded = Cell::new(0);
    let show = |at: u32| {
        let decode = |_| {
            decoded.set(decoded.get() + 1);
            Some(DynamicImage::new_rgb8(8000, 8000))
        };
        assert!(bases.fitted((&look(format!("{at}.png"), content), 10), decode).is_some());
    };
    [0, 1, 0, 1].into_iter().for_each(show);
    assert_eq!(decoded.get(), 2, "two such fit");
    [2, 1].into_iter().for_each(show);
    assert_eq!(decoded.get(), 3, "the oldest made way");
    show(0);
    assert_eq!(decoded.get(), 4);
}
