use std::fs;

use super::*;
use crate::testing::{astronaut_and_gone, test_photo};

fn signature(seed: f32) -> Signature {
    Signature::made_up(seed).expect("signature")
}

fn hash(byte: u8) -> ContentHash {
    ContentHash::from_bytes([byte; 32])
}

fn two_photos() -> Faces {
    let area = Area { x: 5000, y: 4000, w: 2000, h: 2500 };
    let faces = vec![
        Spotted { area, signature: Some(signature(1.0)), apart: false },
        Spotted { area, signature: None, apart: true },
    ];
    let mut index = Faces::default();
    index.extend([(hash(1), Searched::default()), (hash(2), Searched { recognised: true, faces })]);
    index
}

#[test]
fn what_was_found_is_saved_and_read_back() {
    let cache = tempfile::tempdir().expect("temp");
    let faces = two_photos();
    faces.save(cache.path()).expect("save");
    let back = Faces::load(cache.path());
    assert_eq!(back, faces);
    assert_eq!(back.len(), 2);
    assert!(!back.needs(hash(2), true));
    assert!(back.needs(hash(1), true), "searched without recognising");
    assert!(!back.needs(hash(1), false));
    assert!(back.needs(hash(3), false));
    assert!(back.get(hash(2)).is_some_and(|s| s.faces.len() == 2));
    assert_eq!([1, 2, 3].map(|photo| back.are_on(hash(photo))), [false, true, false]);
}

#[test]
fn broken_lines_are_skipped() {
    let cache = tempfile::tempdir().expect("temp");
    let good = format!("{}\t-", ContentHash::from_bytes([1; 32]));
    let lines = [
        "junk".to_owned(),
        format!("{}\tx", ContentHash::from_bytes([2; 32])),
        format!("{}\t-\t1,2,3", ContentHash::from_bytes([3; 32])),
        format!("{}\t-\t1,2,3,4:zz", ContentHash::from_bytes([4; 32])),
        good,
    ];
    fs::write(cache.path().join(Faces::FILE), lines.join("\n")).expect("write");
    let faces = Faces::load(cache.path());
    assert_eq!(faces.len(), 1);
    assert!(Faces::load(Path::new("/no/such/cache")).is_empty());
}

#[test]
fn photos_are_searched_and_unreadable_ones_left_for_later() {
    let Some((root, photos)) = astronaut_and_gone() else { return };
    let found =
        find_faces(root.path(), &photos, None, &Cancel::default(), &|_, _| {}).expect("ran");
    assert_eq!(found.len(), 1);
    let searched = &found[0].1;
    assert!(!searched.recognised && searched.faces.len() == 1);
    let [x, y, w, h] = searched.faces[0].area.fractions();
    assert!((0.3..0.7).contains(&x) && y < 0.5 && w > 0.1 && h > 0.1, "{x} {y} {w} {h}");
    let cancel = Cancel::default();
    cancel.request();
    assert!(find_faces(root.path(), &photos, None, &cancel, &|_, _| {}).is_err());
}

/// With the real ffmpeg, when this machine has one: a video of the
/// astronaut is searched on the frame its thumbnail shows, and her face
/// is where it is in the photo.
#[test]
fn videos_are_searched_on_their_thumbnail_frame() {
    let Some(astronaut) = test_photo("astronaut.jpg") else { return };
    let root = tempfile::tempdir().expect("temp");
    fs::write(root.path().join("astronaut.jpg"), astronaut).expect("write");
    let picture = ["-loop", "1", "-i", "astronaut.jpg", "-t", "2", "-pix_fmt", "yuv420p"];
    let even = ["-vf", "scale=trunc(iw/2)*2:trunc(ih/2)*2"];
    let clip = root.path().join("clip.mp4");
    if !sin_fixtures::filmed(&[&picture[..], &even].concat(), &clip).expect("filmed") {
        return;
    }
    let files = ["astronaut.jpg", "clip.mp4"].map(|name| (PathBuf::from(name), hash(1)));
    let found = find_faces(root.path(), &files, None, &Cancel::default(), &|_, _| {}).expect("ran");
    let [(_, photo), (_, video)] = &found[..] else { panic!("{found:?}") };
    let [photo, video] = [photo, video].map(|searched| searched.faces[0].area);
    assert!(same_face(photo, video), "{photo:?} {video:?}");
}

/// With the real model, when `SIN_FACE_MODEL` names its file.
#[test]
fn recognised_faces_carry_signatures() {
    let Some(model) = std::env::var_os("SIN_FACE_MODEL") else { return };
    let Some(astronaut) = test_photo("astronaut.jpg") else { return };
    let recognizer = Recognizer::from_bytes(&fs::read(model).expect("read")).expect("model");
    let root = tempfile::tempdir().expect("temp");
    fs::write(root.path().join("a.jpg"), astronaut).expect("write");
    let photos = [(PathBuf::from("a.jpg"), ContentHash::from_bytes([1; 32]))];
    let found = find_faces(root.path(), &photos, Some(&recognizer), &Cancel::default(), &|_, _| {});
    let searched = &found.expect("ran")[0].1;
    assert!(searched.recognised && searched.faces[0].signature.is_some());
}

fn candidate(photo: &str, seed: f32, name: Option<&str>) -> Candidate {
    Candidate {
        photo: photo.into(),
        area: Area { x: 5000, y: 5000, w: 1000, h: 1000 },
        signature: signature(seed),
        name: name.map(str::to_owned),
        apart: false,
    }
}

#[test]
fn unnamed_faces_gather_and_are_guessed_from_named_ones() {
    let (quarter, half) = (std::f32::consts::FRAC_PI_2, std::f32::consts::PI);
    let faces = [
        candidate("a.jpg", 1.0, None),
        candidate("b.jpg", 1.01, None),
        candidate("c.jpg", 1.0 + half, None),
        candidate("d.jpg", 1.02, Some("Ada")),
        candidate("e.jpg", 1.0 + quarter, None),
        candidate("f.jpg", 1.01 + quarter, None),
    ];
    let found = group(&faces);
    assert_eq!(found.len(), 2, "the lone face makes no group: {found:?}");
    let ada = found.iter().find(|g| g.faces.iter().any(|(p, _)| p.ends_with("a.jpg")));
    assert_eq!(ada.and_then(|g| g.guess.as_deref()), Some("Ada"));
    assert!(found.iter().any(|g| g.guess.is_none()));
    assert_eq!(group(&[]), Vec::<Group>::new());
}

#[test]
fn a_face_taken_out_of_a_group_stays_out() {
    let faces = [
        candidate("a.jpg", 1.0, None),
        candidate("b.jpg", 1.01, None),
        Candidate { apart: true, ..candidate("c.jpg", 1.02, None) },
    ];
    let found = group(&faces);
    assert_eq!(found.len(), 1);
    assert!(found[0].faces.iter().all(|(photo, _)| !photo.ends_with("c.jpg")));
}

#[test]
fn taking_a_face_out_is_kept_through_a_newer_search() {
    let area = Area { x: 5000, y: 4000, w: 2000, h: 2500 };
    let mut index = two_photos();
    assert_eq!(index.set_apart(hash(2), area, true), Some(false));
    assert_eq!(index.set_apart(hash(1), area, true), None, "no face there");
    assert_eq!(index.set_apart(hash(9), area, true), None, "never searched");
    let mut newer = two_photos();
    newer.extend([(hash(3), Searched::default())]);
    assert!(index.take(newer.clone()), "the mark is carried over");
    assert!(index.get(hash(2)).is_some_and(|s| s.faces.iter().all(|f| f.apart)));
    assert_eq!(index.len(), 3);
    assert!(!index.clone().take(index.clone()), "nothing new to keep");
}

#[test]
fn the_same_face_is_where_each_centre_lies_in_the_other() {
    let face = Area { x: 5000, y: 5000, w: 2000, h: 2000 };
    assert!(same_face(face, Area { x: 5600, y: 4500, w: 1800, h: 2400 }));
    assert!(!same_face(face, Area { x: 7000, y: 5000, w: 2000, h: 2000 }));
    assert!(!same_face(face, Area { x: 5000, y: 5000, w: 20, h: 20 }), "a speck inside is not it");
}

#[test]
fn boxes_are_trimmed_to_the_picture() {
    let found = |rect| Found { rect, marks: [[0.0; 2]; 5], score: 1.0 };
    let area = area_of(&found([-10.0, -10.0, 60.0, 60.0]), (100, 100)).expect("area");
    assert_eq!(area, Area { x: 2500, y: 2500, w: 5000, h: 5000 });
    assert!(area_of(&found([200.0, 0.0, 10.0, 10.0]), (100, 100)).is_none());
}

#[test]
fn faces_that_could_not_be_told_apart_are_looked_at_again() {
    let face =
        |side: f32| Found { rect: [10.0, 10.0, side, side], marks: [[0.0; 2]; 5], score: 1.0 };
    let (large, small) = (face(SMALLEST_TO_RECOGNISE), face(SMALLEST_TO_RECOGNISE - 1.0));
    let told = |_: &Found| Some(signature(1.0));
    let failed = |_: &Found| None;
    let search = |faces: &[Found], describe| searched(faces, (400, 400), describe);
    assert!(search(&[large, small], Some(&told)).recognised, "too small to be told apart");
    let missed = search(&[large, small], Some(&failed));
    assert!(!missed.recognised && missed.faces.len() == 2, "the faces themselves are kept");
    assert!(search(&[small], Some(&failed)).recognised);
    assert!(!search(&[large], None).recognised);
}
