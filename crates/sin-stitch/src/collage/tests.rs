use image::{Rgb, RgbImage};
use std::path::PathBuf;

use sin_catalog::{Develop, Rotation};
use sin_core::{ContentHash, Dimensions};

use super::*;

const RED: [u8; 3] = [220, 20, 20];
const BLUE: [u8; 3] = [20, 20, 220];

fn library() -> tempfile::TempDir {
    let root = tempfile::tempdir().expect("temp");
    let write = |name: &str, (w, h): (u32, u32), colour: [u8; 3]| {
        let photo = DynamicImage::ImageRgb8(RgbImage::from_pixel(w, h, Rgb(colour)));
        fs::write(root.path().join(name), encode_jpeg(&photo, 95)).expect("photo");
    };
    write("red.jpg", (600, 400), RED);
    write("blue.jpg", (300, 450), BLUE);
    root
}

fn item(name: &str) -> SheetItem {
    SheetItem {
        relative: name.into(),
        content: ContentHash::from_bytes([0; 32]),
        rotation: Rotation::default(),
        develop: Develop::default(),
    }
}

fn near(pixel: Rgba<u8>, colour: [u8; 3]) -> bool {
    pixel.0[..3].iter().zip(colour).all(|(&a, b)| a.abs_diff(b) < 40)
}

fn draw(style: Style) -> Collage {
    let root = library();
    let items = [item("red.jpg"), item("gone.jpg"), item("blue.jpg")];
    let options = CollageOptions { style, ..CollageOptions::default() };
    render(root.path(), &items, options, &Cancel::default(), &|_| {}).expect("collage")
}

#[test]
fn a_space_is_filled_with_the_middle_of_a_photo() {
    let lit = |is_middle| if is_middle { Rgba([255; 4]) } else { Rgba([0, 0, 0, 255]) };
    let wide = RgbaImage::from_fn(41, 20, |x, _| lit((10..30).contains(&x)));
    let tall = RgbaImage::from_fn(20, 41, |_, y| lit((10..30).contains(&y)));
    for photo in [wide, tall] {
        let found = filled(&photo, 20, 20);
        assert!(found.pixels().all(|pixel| pixel.0 == [255; 4]));
    }
}

#[test]
fn grids_and_mosaics_fill_their_spaces_in_order() {
    for style in [Style::Grid, Style::Mosaic] {
        let collage = draw(style).picture;
        assert_eq!(collage.dimensions(), (3000, 2000));
        let cells = match style {
            Style::Grid => grid(2, (3000, 2000), LONG / 150),
            _ => mosaic(&[1.5, 300.0 / 450.0], (3000, 2000), LONG / 150),
        };
        let centre =
            |cell: Cell| *collage.get_pixel(cell.x + cell.width / 2, cell.y + cell.height / 2);
        assert!(near(centre(cells[0]), RED), "{style:?}");
        assert!(near(centre(cells[1]), BLUE), "{style:?}");
        assert!(near(*collage.get_pixel(2, 2), [255, 255, 255]));
    }
}

#[test]
fn a_pile_tilts_framed_photos_over_the_background() {
    let Collage { picture: collage, making } = draw(Style::Pile);
    let shown: Vec<&str> = making.originals.iter().map(|one| one.name.as_str()).collect();
    assert_eq!(shown, ["red.jpg", "blue.jpg"], "without the one that could not be read");
    let colours: Vec<[u8; 3]> =
        collage.pixels().step_by(997).map(|p| [p.0[0], p.0[1], p.0[2]]).collect();
    assert!(colours.iter().any(|&c| near(Rgba([c[0], c[1], c[2], 255]), RED)));
    assert!(colours.iter().any(|&c| near(Rgba([c[0], c[1], c[2], 255]), BLUE)));
    let placed = spots(7, (3000, 2000));
    assert_eq!(placed, spots(7, (3000, 2000)));
    assert!(placed.iter().all(|spot| spot.tilt.abs() <= 12.0));
    assert!(placed.iter().any(|spot| spot.tilt != 0.0));
}

#[test]
fn frames_are_white_and_turned_photos_have_clear_corners() {
    let blue = RgbaImage::from_pixel(100, 50, Rgba([20, 20, 220, 255]));
    let framed = pile::framed(&blue, 200);
    assert_eq!(framed.dimensions(), (200, 108));
    assert_eq!(framed.get_pixel(1, 1).0, [255; 4]);
    assert!(near(*framed.get_pixel(100, 54), BLUE));
    let square = RgbaImage::from_pixel(100, 100, Rgba([255; 4]));
    let tilted = pile::turned(&square, 45.0);
    assert_eq!(tilted.dimensions(), (142, 142));
    assert_eq!(tilted.get_pixel(0, 0).0[3], 0);
    assert_eq!(tilted.get_pixel(71, 71).0[3], 255);
    assert_eq!(pile::turned(&square, 0.0).dimensions(), (100, 100));
}

#[test]
fn black_backgrounds_and_no_gaps_reach_the_edges() {
    let photos = [RgbaImage::from_pixel(40, 30, Rgba([220, 20, 20, 255]))];
    let black = CollageOptions { white: false, ..CollageOptions::default() };
    assert!(near(*compose(&photos, black).get_pixel(1, 1), [0, 0, 0]));
    let tight = CollageOptions { spaced: false, style: Style::Grid, ..CollageOptions::default() };
    assert!(near(*compose(&photos, tight).get_pixel(0, 0), RED));
}

#[test]
fn nothing_readable_or_a_cancel_makes_no_collage() {
    let root = library();
    let none = render(
        root.path(),
        &[item("gone.jpg")],
        CollageOptions::default(),
        &Cancel::default(),
        &|_| {},
    );
    assert_eq!(none, Err("None of the photos could be read.".to_owned()));
    let cancel = Cancel::default();
    cancel.request();
    let stopped =
        render(root.path(), &[item("red.jpg")], CollageOptions::default(), &cancel, &|_| {});
    assert_eq!(stopped, Err("Stopped making the collage.".to_owned()));
}

#[test]
fn collages_are_saved_beside_others_with_their_facts() {
    let root = library();
    let options = CollageOptions { spaced: false, ..CollageOptions::default() };
    let making = options.making(vec![item("red.jpg").original()]);
    let collage = Collage { picture: RgbaImage::from_pixel(30, 20, Rgba([255; 4])), making };
    let first = save(root.path(), &collage).expect("saved");
    let second = save(root.path(), &collage).expect("saved");
    assert_eq!(first.path, PathBuf::from("Collages/Collage.jpg"));
    assert_eq!(second.path, PathBuf::from("Collages/Collage (2).jpg"));
    let bytes = fs::read(root.path().join(&first.path)).expect("read");
    assert_eq!(first.content, ContentHash::from_bytes(*blake3::hash(&bytes).as_bytes()));
    assert_eq!(first.shape, Dimensions::try_new(30, 20));
    assert_eq!(first.bytes, u64::try_from(bytes.len()).expect("size"));
    assert!(first.modified.is_some() && first.local.is_none());
    let said = sin_catalog::xmp::making_in(&bytes).expect("how it was made");
    assert_eq!(said, collage.making);
    let set: Vec<String> =
        said.settings.into_iter().map(|(name, value)| name + "=" + &value).collect();
    assert_eq!(set, ["Style=Mosaic", "Shape=3:2", "White=true", "Spaced=false"]);
}

#[test]
fn shapes_have_their_long_side_and_photos_load_smaller_in_crowds() {
    let sizes: Vec<(u32, u32)> = Shape::ALL.iter().map(|shape| shape.pixels()).collect();
    assert_eq!(sizes, [(3000, 2000), (2000, 3000), (3000, 2250), (3000, 3000), (3000, 1687)]);
    assert_eq!((load_side(1), load_side(9), load_side(10_000)), (3000, 2000, 400));
    assert_eq!(Style::ALL.map(|(name, _)| name), ["Grid", "Mosaic", "Pile"]);
}

#[test]
fn every_choice_reads_back_and_a_crowd_with_one_gone_is_made_as_the_rest_alone() {
    for (at, shape) in Shape::ALL.into_iter().enumerate() {
        let (_, style) = Style::ALL[at % 3];
        let options = CollageOptions { style, shape, white: at % 2 == 0, spaced: at < 2 };
        assert_eq!(CollageOptions::from_making(&options.making(Vec::new())), Some(options));
    }
    assert_eq!(CollageOptions::from_making(&Making::new(WHAT, Vec::new())), None);
    let root = library();
    let there = ["red.jpg", "blue.jpg"].repeat(3).into_iter().map(item).collect::<Vec<_>>();
    let all = [there.clone(), vec![item("gone.jpg")]].concat();
    assert_ne!(load_side(7), load_side(6), "read at another size");
    let of = |items: &[SheetItem]| {
        render(root.path(), items, CollageOptions::default(), &Cancel::default(), &|_| {})
    };
    assert!(of(&all) == of(&there), "to the pixel");
}

#[test]
fn a_tossed_photo_lies_about_its_spot_with_a_shadow_below_it() {
    let green = Rgba([0, 200, 0, 255]);
    let mut canvas = RgbaImage::from_pixel(240, 220, green);
    let photo = RgbaImage::from_pixel(10, 5, Rgba([0, 0, 250, 255]));
    let spot = pile::Spot { centre: (120.0, 110.0), tilt: 0.0, side: 160 };
    pile::toss(&mut canvas, &[photo], &[spot]);
    // WHY: 160 by 86 pixels with its border, and a shadow two pixels off
    let at = |x, y| *canvas.get_pixel(x, y);
    let (white, shade) = (Rgba([255; 4]), Rgba([0, 133, 0, 255]));
    assert_eq!([at(39, 110), at(40, 110), at(199, 110)], [green, white, white]);
    assert_eq!([at(120, 66), at(120, 67), at(120, 152)], [green, white, white]);
    assert_eq!([at(200, 110), at(201, 110), at(202, 110)], [shade, shade, green]);
    assert_eq!([at(120, 153), at(120, 154), at(120, 155)], [shade, shade, green]);
    assert!(near(at(120, 110), [0, 0, 250]));
}
