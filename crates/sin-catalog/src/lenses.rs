//! Lens profiles from lensfun's database, read from the copy the user
//! already has.
//!
//! darktable, `RawTherapee` and most Linux systems carry one. The
//! database is shared under a share-alike licence, so it is read where
//! it lies rather than shipped (ADR 0055).
//!
//! A photo's lens is found as lensfun finds it: by every word of the
//! name the camera wrote, on a mount the camera takes, measured on a
//! sensor no larger than the camera's. A camera with a built-in lens is
//! matched by its own mount when it names no lens.

mod fit;

use crate::develop::{Bend, Fringe, Profile};
use crate::xml::{self, Attr, Element};

/// What a photo says of the camera and lens that took it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shot {
    /// The camera's maker, as it writes it.
    pub camera_maker: String,
    /// The camera's model, as it writes it.
    pub camera_model: String,
    /// The lens's maker, as the camera writes it.
    pub lens_maker: String,
    /// The lens's model, as the camera writes it.
    pub lens_model: String,
    /// The focal length in millimetres.
    pub focal: f64,
    /// The aperture, as an f-number.
    pub aperture: Option<f64>,
    /// How far away the focus was, in metres.
    pub distance: Option<f64>,
    /// The crop factor the photo's own details imply, for a camera the
    /// database does not know.
    pub crop: Option<f64>,
}

/// A profile found for a photo, and the lens it was measured for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// The lens's name, as the database gives it.
    pub lens: String,
    /// Its faults at the photo's focal length and aperture.
    pub profile: Profile,
}

/// The mounts, cameras and lenses of the database files read.
#[derive(Debug, Default)]
pub struct Lenses {
    mounts: Vec<(String, Vec<String>)>,
    cameras: Vec<Body>,
    known: Vec<Glass>,
}

/// A camera: maker and model folded to lower case.
#[derive(Debug)]
struct Body {
    maker: String,
    model: String,
    mount: String,
    crop: f64,
}

/// A lens and its measurements.
#[derive(Debug)]
struct Glass {
    maker: String,
    name: String,
    words: Vec<String>,
    mounts: Vec<String>,
    crop: f64,
    aspect: f64,
    focal: Option<(f64, f64)>,
    bends: Vec<(f64, Bend)>,
    fringes: Vec<(f64, Fringe)>,
    shades: Vec<fit::Shade>,
}

impl Lenses {
    /// Adds the mounts, cameras and lenses of one database file, and
    /// says how many lenses it held. A lens can be listed more than once,
    /// measured on sensors of different sizes; every listing is kept, and
    /// the camera's crop factor chooses between them.
    ///
    /// # Errors
    ///
    /// Fails when the text is not XML or not a lens database.
    pub fn add(&mut self, text: &str) -> Result<usize, String> {
        let document = xml::parse(text).ok_or("This is not readable XML.")?;
        let root = document.root().filter(|root| root.name.local == "lensdatabase");
        let root = root.ok_or("This is not a lens database.")?;
        let before = self.known.len();
        for element in root.elements() {
            match element.name.local.as_str() {
                "mount" => self.mounts.extend(mount(element)),
                "camera" => self.cameras.extend(body(element)),
                "lens" => self.known.extend(glass(element)),
                _ => {}
            }
        }
        Ok(self.known.len() - before)
    }

    /// How many lenses the database files read describe.
    #[must_use]
    pub const fn len(&self) -> usize {
        self.known.len()
    }

    /// Whether no lens has been read.
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.known.is_empty()
    }

    /// The profile of the lens that took `shot`, worked out for its focal
    /// length, aperture and camera.
    #[must_use]
    pub fn find(&self, shot: &Shot) -> Option<Found> {
        let camera = self.camera(shot);
        let glass = self.lens(shot, camera)?;
        let crop = camera.map(|camera| camera.crop).or(shot.crop).unwrap_or(glass.crop);
        let profile = glass.profile(shot, crop)?;
        Some(Found { lens: glass.name.clone(), profile })
    }

    fn camera(&self, shot: &Shot) -> Option<&Body> {
        let (maker, model) = (folded(&shot.camera_maker), folded(&shot.camera_model));
        self.cameras.iter().find(|camera| camera.maker == maker && camera.model == model)
    }

    /// The best match, as lensfun scores it, or for a camera with a
    /// built-in lens that names none, the lens of its own mount.
    fn lens(&self, shot: &Shot, camera: Option<&Body>) -> Option<&Glass> {
        let words = words(&shot.lens_model);
        if words.is_empty() {
            return camera.and_then(|camera| self.built_in(camera));
        }
        let mounts = camera.map(|camera| self.takes(&camera.mount)).unwrap_or_default();
        let crop = camera.map(|camera| camera.crop).or(shot.crop);
        let scored = self.known.iter().rev();
        let scored =
            scored.filter_map(|glass| Some((glass.score(shot, &words, (&mounts, crop))?, glass)));
        // WHY: the first best, as lensfun's stable sort leaves it
        scored.max_by_key(|(score, _)| *score).map(|(_, glass)| glass)
    }

    /// The mounts a camera on `mount` takes: its own first, then those
    /// it is declared to take too.
    fn takes(&self, mount: &str) -> Vec<String> {
        let compatible = self.mounts.iter().filter(|(name, _)| name.eq_ignore_ascii_case(mount));
        let compatible = compatible.flat_map(|(_, compatible)| compatible.iter().cloned());
        std::iter::once(mount.to_owned()).chain(compatible).collect()
    }

    /// The lens of a camera whose mount is its own, as compact cameras'
    /// are: no mount of that name is declared for other lenses to fit.
    fn built_in(&self, camera: &Body) -> Option<&Glass> {
        let declared = self.mounts.iter().any(|(name, _)| name.eq_ignore_ascii_case(&camera.mount));
        let fits =
            |glass: &&Glass| glass.mounts.iter().any(|m| m.eq_ignore_ascii_case(&camera.mount));
        let mut fitting = self.known.iter().filter(fits);
        let first = fitting.next().filter(|_| !declared)?;
        // WHY: the standard setting, before any converter fitted to the front
        Some(fitting.chain([first]).find(|g| g.name.contains("(Standard)")).unwrap_or(first))
    }
}

impl Glass {
    /// How well the lens matches a shot taken on a camera taking
    /// `mounts`, its crop factor `crop`; none for no match.
    fn score(
        &self,
        shot: &Shot,
        words: &[String],
        (mounts, crop): (&[String], Option<f64>),
    ) -> Option<u32> {
        self.reaches(shot.focal).then_some(())?;
        let crop_score = crop.map_or(Some(0), |crop| crop_score(crop, self.crop))?;
        let mount_score = self.mount_score(mounts)?;
        let maker_score = self.maker_score(&shot.lens_maker)?;
        Some(crop_score + mount_score + maker_score + named_score(words, &self.words)?)
    }

    /// Whether the lens reaches the focal length, when both are known.
    fn reaches(&self, focal: f64) -> bool {
        self.focal
            .is_none_or(|(low, high)| focal <= 0.0 || (low * 0.99..=high * 1.01).contains(&focal))
    }

    /// Ten if the lens fits the camera's own mount, nine if another it
    /// takes, none if neither; nothing if either is not known.
    fn mount_score(&self, mounts: &[String]) -> Option<u32> {
        if mounts.is_empty() || self.mounts.is_empty() {
            return Some(0);
        }
        let at = mounts.iter().position(|m| self.mounts.iter().any(|g| g.eq_ignore_ascii_case(m)));
        at.map(|at| if at == 0 { 10 } else { 9 })
    }

    /// Ten if the makers agree, none if they differ; nothing if either is
    /// not known.
    fn maker_score(&self, maker: &str) -> Option<u32> {
        let maker = folded(maker);
        if maker.is_empty() || self.maker.is_empty() {
            Some(0)
        } else {
            (maker == self.maker).then_some(10)
        }
    }
}

/// Lensfun's preference for a lens measured on a sensor just larger than
/// nothing and no larger than the camera's: none when the camera's crop
/// factor is under 96 % of the lens's.
fn crop_score(camera: f64, measured: f64) -> Option<u32> {
    if camera < measured * 0.96 {
        return None;
    }
    let steps = [(1.41, 2), (1.31, 4), (1.21, 6), (1.11, 8), (1.01, 10), (1.0, 5)];
    Some(steps.iter().find(|(over, _)| camera >= measured * over).map_or(3, |&(_, score)| score))
}

/// Every word of the camera's name for the lens must be in the
/// database's: lensfun's score of how many words the two share.
fn named_score(written: &[String], known: &[String]) -> Option<u32> {
    let mut left: Vec<&String> = known.iter().collect();
    for word in written {
        let at = left.iter().position(|known| *known == word)?;
        left.swap_remove(at);
    }
    let total = u32::try_from(written.len() + known.len()).ok()?;
    Some(u32::try_from(written.len()).ok()? * 200 / total.max(1))
}

/// A name split as lensfun splits it: runs of digits (with points), of
/// punctuation, and of anything else, folded to lower case and sorted,
/// leaving out lone punctuation and a lone "f".
pub(crate) fn words(name: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut chars = name.chars().peekable();
    while let Some(first) = chars.next() {
        if !first.is_whitespace() {
            found.extend(word(first, &mut chars));
        }
    }
    found.sort();
    found
}

/// The word starting with `first`, unless it is one lensfun leaves out.
fn word(first: char, chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Option<String> {
    let mut word = String::from(first);
    let same = |c: &char| {
        !c.is_whitespace() && (kind(*c) == kind(first) || (kind(first) == Kind::Digit && *c == '.'))
    };
    while let Some(next) = chars.next_if(same) {
        word.push(next);
    }
    let lone = word.len() == 1 && (kind(first) == Kind::Mark || first.eq_ignore_ascii_case(&'f'));
    (!lone || first == '*' || first == '+').then(|| word.to_lowercase())
}

#[derive(PartialEq, Eq)]
enum Kind {
    Digit,
    Mark,
    Other,
}

const fn kind(c: char) -> Kind {
    match c {
        _ if c.is_ascii_digit() => Kind::Digit,
        _ if c.is_ascii_punctuation() => Kind::Mark,
        _ => Kind::Other,
    }
}

fn folded(text: &str) -> String {
    text.trim().to_lowercase()
}

/// The text of each child named `local` that names no language.
fn texts<'a>(element: &'a Element, local: &'a str) -> impl Iterator<Item = String> + 'a {
    element
        .elements()
        .filter(move |child| child.name.local == local)
        .filter(|child| !child.attrs.iter().any(|attr| attr.name.local == "lang"))
        .map(|child| child.text().trim().to_owned())
}

fn text(element: &Element, local: &str) -> Option<String> {
    texts(element, local).next()
}

/// An attribute without a namespace, as a number.
fn number(element: &Element, local: &str) -> Option<f64> {
    let attr = element.attrs.iter().find(|attr| attr.name.ns.is_none() && attr.name.local == local);
    attr.map(Attr::value)?.trim().parse().ok()
}

fn mount(element: &Element) -> Option<(String, Vec<String>)> {
    Some((text(element, "name")?, texts(element, "compat").collect()))
}

fn body(element: &Element) -> Option<Body> {
    Some(Body {
        maker: folded(&text(element, "maker")?),
        model: folded(&text(element, "model")?),
        mount: text(element, "mount").unwrap_or_default(),
        crop: text(element, "cropfactor")?.parse().ok()?,
    })
}

/// The longer side over the shorter, written as a number or as "4:3".
fn aspect(text: &str) -> Option<f64> {
    match text.split_once(':') {
        Some((long, short)) => {
            Some(long.trim().parse::<f64>().ok()? / short.trim().parse::<f64>().ok()?)
        }
        None => text.trim().parse().ok(),
    }
}

fn glass(element: &Element) -> Option<Glass> {
    let name = text(element, "model")?;
    let calibration = element.elements().find(|child| child.name.local == "calibration")?;
    let (bends, fringes, shades) = fit::measurements(calibration);
    let focal = element.elements().find(|child| child.name.local == "focal").and_then(|focal| {
        let value = number(focal, "value");
        Some((number(focal, "min").or(value)?, number(focal, "max").or(value)?))
    });
    Some(Glass {
        maker: folded(&text(element, "maker").unwrap_or_default()),
        words: words(&name),
        name,
        mounts: texts(element, "mount").collect(),
        crop: text(element, "cropfactor")?.parse().ok()?,
        aspect: text(element, "aspect-ratio").and_then(|text| aspect(&text)).unwrap_or(1.5),
        focal: focal.or_else(|| fit::reach(&bends, &fringes, &shades)),
        bends,
        fringes,
        shades,
    })
}

#[cfg(test)]
mod tests;
