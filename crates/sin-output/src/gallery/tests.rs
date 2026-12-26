use image::RgbImage;

use super::*;
use crate::watermark::Corner;

fn photo_root() -> tempfile::TempDir {
    let root = tempfile::tempdir().expect("temp");
    let wide = DynamicImage::ImageRgb8(RgbImage::from_pixel(1200, 800, image::Rgb([200, 120, 40])));
    fs::write(root.path().join("wide.jpg"), encode_jpeg(&wide, 90)).expect("write");
    fs::write(root.path().join("broken.jpg"), b"not a photo").expect("write");
    root
}

fn mark() -> Mark {
    let content = sin_core::ContentHash::from_bytes([7; 32]);
    let facts = sin_core::Facts::bare("a.jpg".into(), sin_core::MediaKind::Photo, content);
    Mark::of(&sin_catalog::Entry::new(facts, sin_catalog::Meta::default()))
}

fn item(relative: &str, caption: &str) -> GalleryItem {
    GalleryItem {
        relative: relative.into(),
        mark: mark(),
        rotation: Rotation::default(),
        develop: Develop::default(),
        caption: caption.into(),
        when: "21 April 2009".into(),
        xmp: None,
    }
}

fn options(parent: &Path) -> GalleryOptions {
    GalleryOptions {
        parent: parent.into(),
        title: "Trip <to> \"Rome\"".into(),
        side: 600,
        watermark: None,
    }
}

fn run(root: &Path, items: &[GalleryItem], options: &GalleryOptions) -> Gallery {
    make(root, items, options, &Cancel::default(), &|_| {}).expect("a gallery")
}

#[test]
fn a_page_with_large_photos_and_thumbnails_is_made_in_a_new_folder() {
    let (root, out) = (photo_root(), tempfile::tempdir().expect("temp"));
    let items =
        [item("wide.jpg", "Tom & Jerry's <day>"), item("broken.jpg", ""), item("wide.jpg", "")];
    let gallery = run(root.path(), &items, &options(out.path()));
    assert_eq!(gallery.page, out.path().join("Trip to Rome").join("index.html"));
    assert_eq!((gallery.shown, gallery.problems.len()), (2, 1));
    let folder = out.path().join("Trip to Rome");
    assert_eq!(image::image_dimensions(folder.join("photos/0001.jpg")).expect("large"), (600, 400));
    assert_eq!(image::image_dimensions(folder.join("thumbs/0003.jpg")).expect("thumb"), (480, 320));
    assert!(!folder.join("photos/0002.jpg").exists());
    let page = fs::read_to_string(&gallery.page).expect("page");
    assert!(page.contains("<title>Trip &lt;to&gt; &quot;Rome&quot;</title>"));
    assert!(page.contains("<p>2 photos</p>"));
    assert!(page.contains(r#"data-caption="Tom &amp; Jerry&#39;s &lt;day&gt;""#));
    assert!(page.contains(r#"href="photos/0003.jpg""#) && page.contains("aspect-ratio: 600 / 400"));
    assert!(page.contains(r#"data-id="0707070707""#), "so that picks find the photo");
    assert!(!page.contains("{{"), "every part filled in");
}

#[test]
fn the_large_photo_carries_the_details_and_both_say_how_they_were_made() {
    let (root, out) = (photo_root(), tempfile::tempdir().expect("temp"));
    let meta = sin_catalog::Meta { creator: Some("Ann".into()), ..Default::default() };
    let with =
        GalleryItem { xmp: Some(sin_catalog::xmp::write(None, &meta)), ..item("wide.jpg", "") };
    let gallery = run(root.path(), &[with], &options(out.path()));
    let folder = gallery.page.parent().expect("folder");
    let read = |part: &str| fs::read(folder.join(part).join("0001.jpg")).expect("photo");
    let large = read("photos");
    let found = sin_catalog::xmp::embedded(&large).map(sin_catalog::xmp::read);
    assert_eq!(found.and_then(|meta| meta.creator).as_deref(), Some("Ann"));
    let small = read("thumbs");
    let found = sin_catalog::xmp::embedded(&small).map(sin_catalog::xmp::read);
    assert_eq!(found, Some(sin_catalog::Meta::default()));
    let [large, small] = [&large, &small].map(|made| sin_catalog::xmp::making_in(made));
    let (large, small) = (large.expect("the large photo's"), small.expect("the thumbnail's"));
    assert_eq!((large.summary(), &large.originals), ("wide.jpg".to_owned(), &small.originals));
    assert_eq!(small, large.with("Thumbnail", &THUMB_SIDE));
}

#[test]
fn another_gallery_of_the_same_name_gets_its_own_folder() {
    let (root, out) = (photo_root(), tempfile::tempdir().expect("temp"));
    let first = run(root.path(), &[item("wide.jpg", "")], &options(out.path()));
    let second = run(root.path(), &[item("wide.jpg", "")], &options(out.path()));
    assert_ne!(first.page, second.page);
    assert_eq!(second.page, out.path().join("Trip to Rome (2)").join("index.html"));
    assert!(fs::read_to_string(&second.page).expect("page").contains("<p>1 photo</p>"));
}

#[test]
fn photos_are_turned_and_stamped_and_stopping_leaves_them_out() {
    let (root, out) = (photo_root(), tempfile::tempdir().expect("temp"));
    let watermark = Some(Watermark { text: "\u{a9} Me".into(), corner: Corner::BottomRight });
    let turned = GalleryItem { rotation: Rotation::quarter_turns(1), ..item("wide.jpg", "") };
    let options = GalleryOptions { watermark, ..options(out.path()) };
    let gallery = run(root.path(), &[turned], &options);
    let large = gallery.page.with_file_name("photos").join("0001.jpg");
    assert_eq!(image::image_dimensions(large).expect("large"), (400, 600));
    let cancel = Cancel::default();
    cancel.request();
    let stopped =
        make(root.path(), &[item("wide.jpg", "")], &options, &cancel, &|_| {}).expect("a page");
    assert_eq!((stopped.shown, stopped.problems.len(), stopped.stopped), (0, 0, true));
}

#[test]
fn titles_become_safe_folder_names() {
    assert_eq!(folder_name("  a/b\\c:d*e?f\"g<h>i|j \n "), "a b c d e f g h i j");
    assert_eq!(folder_name("..."), "Gallery");
    assert_eq!(folder_name(""), "Gallery");
    assert_eq!(folder_name(&"x".repeat(200)).len(), 80);
}

#[test]
fn a_folder_that_cannot_be_made_is_reported() {
    let out = tempfile::tempdir().expect("temp");
    let file = out.path().join("a file");
    fs::write(&file, b"").expect("write");
    let options = GalleryOptions { parent: file, ..options(out.path()) };
    assert!(make(out.path(), &[], &options, &Cancel::default(), &|_| {}).is_err());
}
