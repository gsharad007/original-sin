//! Faces in the library.
//!
//! Each photo is searched once and what was found is
//! remembered by content hash in the cache. Areas are fractions of the
//! photo turned upright by its own orientation, before any turn or crop
//! made here, the same space as named face regions in sidecars.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use image::RgbImage;
use rayon::prelude::*;
use sin_catalog::Area;
use sin_core::ContentHash;
use sin_engine::Cancel;
use sin_faces::{Detector, Found, Recognizer, Signature, groups, nearest};

use crate::files::replace;
use crate::picture::base;

/// Photos are searched at this size: big enough for faces a fiftieth of
/// the picture across, small enough to be quick.
const WORKING_SIDE: u32 = 1600;
/// Faces smaller than this, in pixels at the working size, are too small
/// to tell apart and get no signature.
const SMALLEST_TO_RECOGNISE: f32 = 40.0;
/// How alike unnamed faces must look to be put together. Stricter than
/// the model's own threshold, so one group rarely holds two people.
const GROUP_ALIKE: f32 = 0.45;
/// How alike a group must look to a named person to be offered as them.
const GUESS_ALIKE: f32 = 0.4;

/// One face in one photo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spotted {
    /// Where the face is in the photo.
    pub area: Area,
    /// What the face looks like, when the recogniser was there to say.
    pub signature: Option<Signature>,
    /// Taken out of a group by the user: not like the others, so never
    /// offered in a group again.
    pub apart: bool,
}

/// What searching one photo found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Searched {
    /// Whether the recogniser looked at the faces too.
    pub recognised: bool,
    /// The faces found in it.
    pub faces: Vec<Spotted>,
}

/// Every photo searched so far.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Faces {
    known: HashMap<ContentHash, Searched>,
}

fn file(cache: &Path) -> PathBuf {
    cache.join("faces.tsv")
}

impl Faces {
    /// One line per photo: its content hash, `r` if recognised, then a
    /// field per face of `x,y,w,h` with `:signature` when there is one,
    /// and `!` at the end when the face was taken out of a group.
    pub fn load(cache: &Path) -> Self {
        let text = fs::read_to_string(file(cache)).unwrap_or_default();
        Self { known: text.lines().filter_map(parse_line).collect() }
    }

    /// Writes the faces found so far into the cache folder.
    ///
    /// # Errors
    ///
    /// Fails when the cache file cannot be written.
    pub fn save(&self, cache: &Path) -> std::io::Result<()> {
        let text = self.to_text().map_err(std::io::Error::other)?;
        replace(&file(cache), text.as_bytes())
    }

    fn to_text(&self) -> Result<String, std::fmt::Error> {
        let mut text = String::new();
        for (content, searched) in &self.known {
            write!(text, "{content}\t{}", if searched.recognised { "r" } else { "-" })?;
            for face in &searched.faces {
                write_face(&mut text, face)?;
            }
            text.push('\n');
        }
        Ok(text)
    }

    /// What searching the photo with this content found, if it was searched.
    #[must_use]
    pub fn get(&self, content: ContentHash) -> Option<&Searched> {
        self.known.get(&content)
    }

    /// Whether a photo still needs searching: never searched, or searched
    /// before the recogniser was there.
    #[must_use]
    pub fn needs(&self, content: ContentHash, recognising: bool) -> bool {
        self.known.get(&content).is_none_or(|searched| recognising && !searched.recognised)
    }

    /// Adds what searching some photos found, replacing what was known of
    /// them.
    pub fn extend(&mut self, found: impl IntoIterator<Item = (ContentHash, Searched)>) {
        self.known.extend(found);
    }

    /// Marks the face at `area` of a photo as taken out of its group, or
    /// back in. Returns what it was, if the face is there.
    pub fn set_apart(&mut self, content: ContentHash, area: Area, apart: bool) -> Option<bool> {
        let searched = self.known.get_mut(&content)?;
        let face = searched.faces.iter_mut().find(|face| same_face(face.area, area))?;
        Some(std::mem::replace(&mut face.apart, apart))
    }

    /// Takes a newer search's index, keeping the faces taken out of groups
    /// meanwhile. Returns whether any were kept, so it is saved again.
    pub fn take(&mut self, mut newer: Self) -> bool {
        let mut kept = false;
        for (content, searched) in &self.known {
            if let Some(found) = newer.known.get_mut(content) {
                kept |= keep_apart(found, searched);
            }
        }
        *self = newer;
        kept
    }

    /// How many photos have been searched.
    #[must_use]
    pub fn len(&self) -> usize {
        self.known.len()
    }

    /// Whether no photo has been searched.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.known.is_empty()
    }
}

fn parse_line(line: &str) -> Option<(ContentHash, Searched)> {
    let mut fields = line.split('\t');
    let content = ContentHash::parse_hex(fields.next()?)?;
    let recognised = match fields.next()? {
        "r" => true,
        "-" => false,
        _ => return None,
    };
    let faces = fields.map(parse_face).collect::<Option<Vec<_>>>()?;
    Some((content, Searched { recognised, faces }))
}

fn parse_face(field: &str) -> Option<Spotted> {
    let (field, apart) = field.strip_suffix('!').map_or((field, false), |field| (field, true));
    let (area, signature) = match field.split_once(':') {
        Some((area, hex)) => (area, Some(Signature::from_hex(hex)?)),
        None => (field, None),
    };
    let numbers: Vec<u16> = area.split(',').map(|n| n.parse().ok()).collect::<Option<_>>()?;
    let [x, y, w, h] = numbers[..] else { return None };
    Some(Spotted { area: Area { x, y, w, h }, signature, apart })
}

/// Searches the photos for faces, and describes each face when a
/// recogniser is given. Photos that cannot be read are left out, so a
/// later search tries them again.
///
/// # Errors
///
/// Fails when the face model cannot be loaded or the work is stopped.
pub fn find_faces(
    root: &Path,
    photos: &[(PathBuf, ContentHash)],
    recognizer: Option<&Recognizer>,
    cancel: &Cancel,
    report: &(dyn Fn(usize, usize) + Sync),
) -> Result<Vec<(ContentHash, Searched)>, String> {
    let detector = Detector::new().map_err(|error| error.to_string())?;
    let done = AtomicUsize::new(0);
    let found: Vec<Option<(ContentHash, Searched)>> = photos
        .par_iter()
        .map(|(relative, content)| {
            if cancel.is_requested() {
                return Err("Stopped looking for faces.".to_owned());
            }
            let searched = base(root, relative, WORKING_SIDE)
                .map(|picture| search(&detector, recognizer, &picture.to_rgb8()));
            report(done.fetch_add(1, Ordering::Relaxed) + 1, photos.len());
            Ok(searched.map(|searched| (*content, searched)))
        })
        .collect::<Result<_, _>>()?;
    Ok(found.into_iter().flatten().collect())
}

fn search(detector: &Detector, recognizer: Option<&Recognizer>, picture: &RgbImage) -> Searched {
    let found = detector.find(picture).unwrap_or_default();
    let faces = found
        .iter()
        .filter_map(|face| {
            let area = area_of(face, picture.dimensions())?;
            let big_enough = face.rect[2].min(face.rect[3]) >= SMALLEST_TO_RECOGNISE;
            let signature = recognizer
                .filter(|_| big_enough)
                .and_then(|recognizer| recognizer.describe(picture, face).ok());
            Some(Spotted { area, signature, apart: false })
        })
        .collect();
    Searched { recognised: recognizer.is_some(), faces }
}

/// The face's box as an area of the picture, trimmed to its edges.
fn area_of(face: &Found, (width, height): (u32, u32)) -> Option<Area> {
    let (width, height) = (f64::from(width), f64::from(height));
    let [x, y, w, h] = face.rect.map(f64::from);
    let (left, top) = ((x / width).clamp(0.0, 1.0), (y / height).clamp(0.0, 1.0));
    let (right, bottom) = (((x + w) / width).clamp(0.0, 1.0), ((y + h) / height).clamp(0.0, 1.0));
    let (across, down) = (right - left, bottom - top);
    if across <= 0.0 || down <= 0.0 {
        return None;
    }
    Area::from_fractions(across.mul_add(0.5, left), down.mul_add(0.5, top), across, down)
}

/// A face to group: where it is, what it looks like, and who, if named.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    /// The photo, relative to the library.
    pub photo: PathBuf,
    /// Where the face is in it.
    pub area: Area,
    /// What the face looks like.
    pub signature: Signature,
    /// The person's name, if the user gave one.
    pub name: Option<String>,
    /// Taken out of a group by the user, so left out of every group.
    pub apart: bool,
}

/// Unnamed faces that look like one person.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    /// Each photo and where in it the face is.
    pub faces: Vec<(PathBuf, Area)>,
    /// The named person the group looks like, if one is alike enough.
    pub guess: Option<String>,
}

/// The unnamed faces gathered into groups of two or more that look like
/// one person, largest first, each with a guess from the named faces.
/// Faces taken out of a group are left out.
#[must_use]
pub fn group(candidates: &[Candidate]) -> Vec<Group> {
    let (named, unnamed): (Vec<&Candidate>, Vec<&Candidate>) =
        candidates.iter().partition(|candidate| candidate.name.is_some());
    let unnamed: Vec<&Candidate> = unnamed.into_iter().filter(|c| !c.apart).collect();
    let people = people(&named);
    let signatures: Vec<Signature> = unnamed.iter().map(|c| c.signature.clone()).collect();
    groups(&signatures, GROUP_ALIKE)
        .into_iter()
        .filter(|members| members.len() >= 2)
        .map(|members| {
            let middle = Signature::mean(members.iter().filter_map(|&at| signatures.get(at)));
            let guess = middle.and_then(|middle| nearest(&middle, &people, GUESS_ALIKE).copied());
            let chosen = members.iter().filter_map(|&at| unnamed.get(at));
            let faces = chosen.map(|face| (face.photo.clone(), face.area)).collect();
            Group { faces, guess: guess.map(str::to_owned) }
        })
        .collect()
}

/// Each named person and what their faces look like on average.
fn people<'a>(named: &[&'a Candidate]) -> Vec<(&'a str, Signature)> {
    let mut by_name: HashMap<&str, Vec<&Signature>> = HashMap::new();
    for candidate in named {
        let name = candidate.name.as_deref().unwrap_or_default();
        by_name.entry(name).or_default().push(&candidate.signature);
    }
    by_name.into_iter().filter_map(|(name, faces)| Some((name, Signature::mean(faces)?))).collect()
}

/// Whether two areas mark the same face: each centre lies in the other and
/// neither is more than two and a half times the other's size.
#[must_use]
pub fn same_face(a: Area, b: Area) -> bool {
    let inside = |outer: Area, inner: Area| {
        let (dx, dy) = (u32::from(outer.x.abs_diff(inner.x)), u32::from(outer.y.abs_diff(inner.y)));
        2 * dx <= u32::from(outer.w) && 2 * dy <= u32::from(outer.h)
    };
    let near = |p: u16, q: u16| 5 * u32::from(p) >= 2 * u32::from(q);
    inside(a, b)
        && inside(b, a)
        && near(a.w, b.w)
        && near(b.w, a.w)
        && near(a.h, b.h)
        && near(b.h, a.h)
}

/// Writes one face's line part: its area, signature and whether it is set
/// apart.
fn write_face(text: &mut String, face: &Spotted) -> std::fmt::Result {
    let Area { x, y, w, h } = face.area;
    write!(text, "\t{x},{y},{w},{h}")?;
    if let Some(signature) = &face.signature {
        write!(text, ":{}", signature.to_hex())?;
    }
    if face.apart {
        text.push('!');
    }
    Ok(())
}

/// Sets apart in `found` the faces `searched` had set apart, saying whether
/// any were not apart already.
fn keep_apart(found: &mut Searched, searched: &Searched) -> bool {
    let mut kept = false;
    for face in searched.faces.iter().filter(|face| face.apart) {
        let same = found.faces.iter_mut().find(|f| same_face(f.area, face.area));
        if let Some(same) = same.filter(|same| !same.apart) {
            same.apart = true;
            kept = true;
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASTRONAUT: &[u8] = include_bytes!("../../sin-faces/tests/fixtures/astronaut.jpg");

    fn signature(seed: f32) -> Signature {
        let values: Vec<f32> = (0..128_u8).map(|i| (f32::from(i) + seed).sin()).collect();
        Signature::new(&values).expect("signature")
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
        index.extend([
            (hash(1), Searched::default()),
            (hash(2), Searched { recognised: true, faces }),
        ]);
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
        fs::write(file(cache.path()), lines.join("\n")).expect("write");
        let faces = Faces::load(cache.path());
        assert_eq!(faces.len(), 1);
        assert!(Faces::load(Path::new("/no/such/cache")).is_empty());
    }

    #[test]
    fn photos_are_searched_and_unreadable_ones_left_for_later() {
        let root = tempfile::tempdir().expect("temp");
        fs::write(root.path().join("astronaut.jpg"), ASTRONAUT).expect("write");
        let photos = [
            (PathBuf::from("astronaut.jpg"), ContentHash::from_bytes([1; 32])),
            (PathBuf::from("gone.jpg"), ContentHash::from_bytes([2; 32])),
        ];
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
        let Some(ffmpeg) = crate::video::ffmpeg() else { return };
        let root = tempfile::tempdir().expect("temp");
        fs::write(root.path().join("astronaut.jpg"), ASTRONAUT).expect("write");
        let made = std::process::Command::new(ffmpeg)
            .args(["-nostdin", "-v", "error", "-loop", "1", "-i", "astronaut.jpg", "-t", "2"])
            .args(["-vf", "scale=trunc(iw/2)*2:trunc(ih/2)*2", "-pix_fmt", "yuv420p", "clip.mp4"])
            .current_dir(root.path())
            .status()
            .is_ok_and(|status| status.success());
        assert!(made, "ffmpeg made the clip");
        let files = ["astronaut.jpg", "clip.mp4"].map(|name| (PathBuf::from(name), hash(1)));
        let found =
            find_faces(root.path(), &files, None, &Cancel::default(), &|_, _| {}).expect("ran");
        let [(_, photo), (_, video)] = &found[..] else { panic!("{found:?}") };
        let [photo, video] = [photo, video].map(|searched| searched.faces[0].area);
        assert!(same_face(photo, video), "{photo:?} {video:?}");
    }

    /// With the real model, when `SIN_FACE_MODEL` names its file.
    #[test]
    fn recognised_faces_carry_signatures() {
        let Some(model) = std::env::var_os("SIN_FACE_MODEL") else { return };
        let recognizer = Recognizer::from_bytes(&fs::read(model).expect("read")).expect("model");
        let root = tempfile::tempdir().expect("temp");
        fs::write(root.path().join("a.jpg"), ASTRONAUT).expect("write");
        let photos = [(PathBuf::from("a.jpg"), ContentHash::from_bytes([1; 32]))];
        let found =
            find_faces(root.path(), &photos, Some(&recognizer), &Cancel::default(), &|_, _| {});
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
        assert!(
            !same_face(face, Area { x: 5000, y: 5000, w: 20, h: 20 }),
            "a speck inside is not it"
        );
    }

    #[test]
    fn boxes_are_trimmed_to_the_picture() {
        let found = |rect| Found { rect, marks: [[0.0; 2]; 5], score: 1.0 };
        let area = area_of(&found([-10.0, -10.0, 60.0, 60.0]), (100, 100)).expect("area");
        assert_eq!(area, Area { x: 2500, y: 2500, w: 5000, h: 5000 });
        assert!(area_of(&found([200.0, 0.0, 10.0, 10.0]), (100, 100)).is_none());
    }
}
