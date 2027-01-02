use sin_catalog::develop::{Curve, Finish, Neutral, Part as Turn};

use super::*;

/// Where each picture is looked at: its corners, and places between them as
/// eighths of its width and height.
const PLACES: [(u32, u32); 5] = [(0, 0), (8, 8), (3, 2), (5, 3), (2, 6)];

/// The tools the other checks leave out, or in their other direction.
fn others() -> Vec<Adjust> {
    let spot = Spot::new(0.375, 0.25, 0.1).expect("spot");
    let [from, to] = [(0.1, 0.2), (0.7, 0.9)].map(|(x, y)| Point::new(x, y).expect("point"));
    let area = Area::Graduated { from, to };
    let sky = Local { exposure: -30, saturation: 50, warmth: 40, area };
    vec![
        Adjust::AddLocal(sky),
        Adjust::AddRedEye(spot),
        Adjust::AddPatch(Patch::heal(spot)),
        Adjust::Curve(Curve::new([[64, 40], [192, 220]])),
        Adjust::Neutral(Some(Neutral::new(1300, 800))),
        Adjust::Finish(Finish::Sepia),
        Adjust::Band(1, Turn::Hue, 60),
        Adjust::Optic(Optic::BlueFringe(-90)),
        Adjust::Optic(Optic::Horizontal(-50)),
        Adjust::Effect(Effect::Filter(Some(200))),
        Adjust::Effect(Effect::Vignette(70)),
        Adjust::Clarity(-80),
    ]
}

/// The colours at each of the places, at 16 bits a channel.
fn looked_at(picture: &Deep) -> Vec<u16> {
    let (width, height) = picture.dimensions();
    let at = |(x, y)| picture.get_pixel((width - 1) * x / 8, (height - 1) * y / 8).0;
    PLACES.into_iter().flat_map(|place| at(place).into_iter().take(3)).collect()
}

/// What the edits made of the photo when they came to be as they are, a
/// line for each.
const KEPT: &str = include_str!("kept.txt");

#[test]
fn an_edited_photo_looks_as_it_did_when_it_was_edited() {
    let photo = scene(330, 210);
    let others = others().into_iter().map(|one| recipe(&[one]));
    let recipes: Vec<Develop> = recipes().into_iter().chain(others).collect();
    assert_eq!(recipes.len(), KEPT.lines().count());
    for (recipe, kept) in recipes.iter().zip(KEPT.lines()) {
        let looks = looked_at(&Drawing::new(&photo, recipe, None).whole());
        let was = kept.split_whitespace().map(|level| level.parse::<u16>().expect("a level"));
        // WHY: processors round sines and powers a little differently, by far less than this tenth of a level
        let is_kept = looks.iter().zip(was).all(|(is, was)| is.abs_diff(was) <= 25);
        assert!(is_kept, "{looks:?}, not {kept}, of {recipe:?}");
    }
}
