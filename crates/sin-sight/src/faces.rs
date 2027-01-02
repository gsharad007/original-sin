//! Faces in the library.
//!
//! Each photo is searched once and what was found is
//! remembered by content hash in the cache. Areas are fractions of the
//! photo turned upright by its own orientation, before any turn or crop
//! made here, the same space as named face regions in sidecars.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use image::{DynamicImage, RgbImage};
use sin_catalog::{Area, Held};
use sin_core::ContentHash;
use sin_engine::{Cancel, Cancelled};
use sin_faces::{Detector, Found, Recognizer, Signature, groups, nearest};

use sin_imaging::kept::Kept;
use sin_imaging::kept::each_photo;
use sin_imaging::picture::base;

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
    known: Held<HashMap<ContentHash, Held<Searched>>>,
}

/// One line per photo: its content hash, `r` if recognised, then a field
/// per face of `x,y,w,h` with `:signature` when there is one, and `!` at the
/// end when the face was taken out of a group.
impl Kept for Faces {
    const FILE: &'static str = "faces.tsv";

    fn text(&self) -> Result<String, std::fmt::Error> {
        let mut text = String::new();
        for (content, searched) in self.known.iter() {
            write!(text, "{content}\t{}", if searched.recognised { "r" } else { "-" })?;
            for face in &searched.faces {
                write_face(&mut text, face)?;
            }
            text.push('\n');
        }
        Ok(text)
    }

    fn read(text: &str) -> Self {
        Self { known: text.lines().filter_map(parse_line).collect::<HashMap<_, _>>().into() }
    }
}

impl Faces {
    /// What searching the photo with this content found, if it was searched.
    #[must_use]
    pub fn get(&self, content: ContentHash) -> Option<&Searched> {
        self.known.get(&content).map(|searched| &**searched)
    }

    /// Whether searching the photo with this content found any faces.
    #[must_use]
    pub fn are_on(&self, content: ContentHash) -> bool {
        self.get(content).is_some_and(|searched| !searched.faces.is_empty())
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
        self.known.extend(found.into_iter().map(|(photo, found)| (photo, found.into())));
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
        let some_apart = |searched: &Searched| searched.faces.iter().any(|face| face.apart);
        let apart = self.known.iter().filter(|(_, searched)| some_apart(searched));
        let kept = apart.filter(|(content, searched)| {
            newer.known.get_mut(*content).is_some_and(|found| keep_apart(found, searched))
        });
        let any_kept = kept.count() > 0;
        *self = newer;
        any_kept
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

fn parse_line(line: &str) -> Option<(ContentHash, Held<Searched>)> {
    let mut fields = line.split('\t');
    let content = ContentHash::parse_hex(fields.next()?)?;
    let recognised = match fields.next()? {
        "r" => true,
        "-" => false,
        _ => return None,
    };
    let faces = fields.map(parse_face).collect::<Option<Vec<_>>>()?;
    Some((content, Searched { recognised, faces }.into()))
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
    let look = |detector: &Detector, picture: &DynamicImage| {
        search(detector, recognizer, &picture.to_rgb8())
    };
    detected((root, photos, WORKING_SIDE), (cancel, report), ("Stopped looking for faces.", look))
}

/// What `look` makes of each photo the detector is given, scaled so its
/// longer side is `side`; photos that cannot be read, or of which it makes
/// nothing, are left out.
///
/// # Errors
///
/// Fails when the face model cannot be loaded, or with `stopped` when the
/// work is stopped.
pub(crate) fn detected<T: Send, F: Fn(&Detector, &DynamicImage) -> Option<T> + Sync>(
    (root, photos, side): (&Path, &[(PathBuf, ContentHash)], u32),
    (cancel, report): (&Cancel, &(dyn Fn(usize, usize) + Sync)),
    (stopped, look): (&str, F),
) -> Result<Vec<(ContentHash, T)>, String> {
    let detector = Detector::new().map_err(|error| error.to_string())?;
    each_photo(photos, (cancel, report), |relative, _| {
        base(root, relative, side).and_then(|picture| look(&detector, &picture))
    })
    .map_err(|Cancelled| stopped.to_owned())
}

/// The faces in the picture; none if it could not be searched, so that a
/// later search tries it again.
fn search(
    detector: &Detector,
    recognizer: Option<&Recognizer>,
    picture: &RgbImage,
) -> Option<Searched> {
    let found = detector.find(picture).ok()?;
    let described = |face: &Found| recognizer?.describe(picture, face).ok();
    Some(searched(&found, picture.dimensions(), recognizer.is_some().then_some(&described)))
}

/// Tells a face from others, if it can.
type Describe<'a> = &'a dyn Fn(&Found) -> Option<Signature>;

/// The faces found, each as `describe` tells it from others. If it cannot
/// say of one large enough, they count as not told apart yet.
fn searched(found: &[Found], size: (u32, u32), describe: Option<Describe<'_>>) -> Searched {
    let is_big = |face: &&Found| face.rect[2].min(face.rect[3]) >= SMALLEST_TO_RECOGNISE;
    let signature = |face| describe.filter(|_| is_big(&face)).and_then(|describe| describe(face));
    let faces: Vec<_> = found
        .iter()
        .filter_map(|face| Some((area_of(face, size)?, is_big(&face), signature(face))))
        .collect();
    let recognised =
        describe.is_some() && faces.iter().all(|(_, big, told)| !big || told.is_some());
    let spotted =
        faces.into_iter().map(|(area, _, signature)| Spotted { area, signature, apart: false });
    Searched { recognised, faces: spotted.collect() }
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
mod tests;
