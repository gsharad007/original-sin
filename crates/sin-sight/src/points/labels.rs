//! Words for occasions and kinds of picture, read from a photo's point.
//!
//! The naming model knows a thousand kinds of thing but no birthdays, no
//! sunsets and no screenshots. CLIP learnt from pictures with their
//! captions, so it can weigh a photo against descriptions it was never
//! shown. Each photo is weighed against [`SUBJECTS`], ninety descriptions
//! of what photos commonly show, the way CLIP chooses between captions:
//! each likeness is scaled by the sharpness CLIP learnt, and the results
//! are made into chances that add up to one. A label is given when the
//! subjects it gathers hold more than half the chance between them, so
//! a label wins over every other subject put together.
//!
//! The subjects' points come from the text half of the model and are kept
//! in `labels.bin` beside this file, as photos' points are kept: a scale
//! and 512 bytes each, after a fingerprint of the subjects they were
//! worked out for. After changing the subjects, write the file again by
//! running this module's tests with `SIN_CLIP_MODEL`,
//! `SIN_CLIP_VOCABULARY` and `SIN_WRITE_LABELS=1` set.

use super::{Point, WIDTH};

/// How sharply CLIP chooses between captions: the scale it learnt, as
/// `OpenCLIP` caps it.
const SHARPNESS: f32 = 100.0;
/// The share of the chance a label's subjects must hold.
const SURE: f32 = 0.5;

/// What photos commonly show. Most are here only to be weighed against,
/// so a photo of a garden goes to the garden, not to the nearest label.
const SUBJECTS: &[&str] = &[
    "a photo of a man.",
    "a photo of a woman.",
    "a photo of a child.",
    "a photo of a baby.",
    "a photo of a group of people.",
    "a selfie.",
    "a photo of a couple.",
    "a photo of a family.",
    "a photo of a crowd.",
    "a photo of people playing sports.",
    "a photo of a bride and groom.",
    "a photo of a birthday cake with candles.",
    "a photo of a birthday party.",
    "a photo of a party.",
    "a photo of a christmas tree.",
    "a photo of christmas decorations.",
    "a photo of fireworks.",
    "a photo of a concert.",
    "a photo of a graduation.",
    "a photo of a sunset.",
    "a photo of a sunrise.",
    "a photo of a city at night.",
    "a photo of the night sky.",
    "a photo of a snowy landscape.",
    "a photo of people skiing in the snow.",
    "a photo of a beach.",
    "a photo of mountains.",
    "a photo of a forest.",
    "a photo of a lake.",
    "a photo of the sea.",
    "a photo of a desert.",
    "a photo of a field.",
    "a photo of a garden.",
    "a photo of a park.",
    "a photo of a city street.",
    "a photo of a building.",
    "a photo of a house.",
    "a photo of a church.",
    "a photo of a bridge.",
    "a photo of a road.",
    "a photo of a room.",
    "a photo of a kitchen.",
    "a photo of an office.",
    "a photo of a restaurant.",
    "a photo of the sky.",
    "a photo of clouds.",
    "a photo of a waterfall.",
    "an aerial photo.",
    "a photo of food.",
    "a photo of a meal.",
    "a photo of a drink.",
    "a photo of fruit.",
    "a photo of a cake.",
    "a photo of a dog.",
    "a photo of a cat.",
    "a photo of a bird.",
    "a photo of an animal.",
    "a photo of an insect.",
    "a photo of a flower.",
    "a photo of a plant.",
    "a photo of a tree.",
    "a photo of a car.",
    "a photo of a bicycle.",
    "a photo of a plane.",
    "a photo of a boat.",
    "a photo of a train.",
    "a photo of toys.",
    "a photo of a computer.",
    "a photo of a phone.",
    "a photo of furniture.",
    "a photo of clothes.",
    "a photo of shoes.",
    "a photo of a book.",
    "a photo of an object.",
    "a photo of a statue.",
    "a photo of a flag.",
    "a screenshot of a computer screen.",
    "a screenshot of a phone.",
    "a screenshot of a website.",
    "a photo of a document.",
    "a photo of a receipt.",
    "a scanned page of printed text.",
    "a photo of a whiteboard.",
    "a photo of a sign.",
    "a photo of a map.",
    "a drawing.",
    "a painting.",
    "a diagram.",
    "a photo of a computer screen.",
    "an abstract pattern.",
    "a blurry photo.",
];

/// Each label, and the subjects it gathers.
const LABELS: &[(&str, &[&str])] = &[
    ("baby", &["a photo of a baby."]),
    ("birthday", &["a photo of a birthday cake with candles.", "a photo of a birthday party."]),
    ("sunset", &["a photo of a sunset.", "a photo of a sunrise."]),
    ("wedding", &["a photo of a bride and groom."]),
    ("christmas", &["a photo of a christmas tree.", "a photo of christmas decorations."]),
    ("fireworks", &["a photo of fireworks."]),
    ("night", &["a photo of a city at night.", "a photo of the night sky."]),
    ("snow", &["a photo of a snowy landscape.", "a photo of people skiing in the snow."]),
    (
        "screenshot",
        &[
            "a screenshot of a computer screen.",
            "a screenshot of a phone.",
            "a screenshot of a website.",
        ],
    ),
    (
        "document",
        &["a photo of a document.", "a photo of a receipt.", "a scanned page of printed text."],
    ),
];

/// The subjects' points as kept.
const KEPT: &[u8] = include_bytes!("labels.bin");
/// A scale and the bytes of one point.
const RECORD: usize = 4 + WIDTH;

/// The subjects' points and the subjects each label gathers, read once
/// for each batch of photos to label.
pub(super) struct Subjects {
    /// The subjects' points, in the order of [`SUBJECTS`]; none if the
    /// file was not written again after the subjects changed.
    points: Vec<Point>,
    /// For each label, where its subjects are among [`SUBJECTS`].
    gathered: Vec<Vec<usize>>,
}

impl Subjects {
    /// The subjects as kept in `labels.bin`.
    pub(super) fn kept() -> Self {
        let at = |say: &&str| SUBJECTS.iter().position(|subject| subject == say);
        let gathered =
            LABELS.iter().map(|(_, says)| says.iter().filter_map(at).collect()).collect();
        Self { points: read(KEPT), gathered }
    }

    /// The labels a photo's point earns, one bit each, in the order of
    /// [`LABELS`].
    pub(super) fn earned(&self, point: &Point) -> u32 {
        if self.points.is_empty() {
            return 0;
        }
        let likeness: Vec<f32> = self.points.iter().map(|subject| point.alike(subject)).collect();
        let top = likeness.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let raised: Vec<f32> = likeness.iter().map(|l| (SHARPNESS * (l - top)).exp()).collect();
        let total: f32 = raised.iter().sum();
        let held =
            |gathered: &Vec<usize>| gathered.iter().filter_map(|&at| raised.get(at)).sum::<f32>();
        let won = self.gathered.iter().map(|gathered| held(gathered) > SURE * total);
        won.enumerate().filter(|(_, won)| *won).fold(0, |bits, (n, _)| bits | 1 << n)
    }
}

/// What the subjects say, as a fingerprint the file must start with.
fn fingerprint() -> [u8; 32] {
    let mut hasher = blake3::Hasher::new();
    for subject in SUBJECTS {
        hasher.update(subject.as_bytes()).update(b"\n");
    }
    *hasher.finalize().as_bytes()
}

fn read(bytes: &[u8]) -> Vec<Point> {
    let Some(records) = bytes.strip_prefix(&fingerprint()) else { return Vec::new() };
    let (records, rest) = records.as_chunks::<RECORD>();
    let points: Vec<Point> = records.iter().filter_map(|record| Point::parse(record)).collect();
    let whole = rest.is_empty() && points.len() == SUBJECTS.len();
    if whole { points } else { Vec::new() }
}

/// The words for the bits.
pub(super) fn words(bits: u32) -> impl Iterator<Item = &'static str> {
    let given = LABELS.iter().enumerate().filter(move |(n, _)| bits & 1 << n != 0);
    given.map(|(_, (word, _))| *word)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;

    #[test]
    fn every_subject_has_its_kept_point_and_every_label_its_subjects() {
        let subjects = Subjects::kept();
        assert_eq!(subjects.points.len(), SUBJECTS.len(), "write labels.bin again");
        let lengths: Vec<usize> = subjects.gathered.iter().map(Vec::len).collect();
        let wanted: Vec<usize> = LABELS.iter().map(|(_, says)| says.len()).collect();
        assert_eq!(lengths, wanted, "every label's subjects are among the subjects");
        assert!(LABELS.len() <= 32, "a bit for each");
        assert!(read(&KEPT[..KEPT.len() - 1]).is_empty(), "a point cut short");
        assert!(read(&KEPT[..KEPT.len() - RECORD]).is_empty(), "a point missing");
        assert!(read(&KEPT[1..]).is_empty(), "for other subjects");
    }

    /// A point's numbers, back from its bytes.
    fn numbers(point: &Point) -> Vec<f32> {
        point.bytes.iter().map(|byte| f32::from(*byte) * point.scale).collect()
    }

    #[test]
    fn a_photo_just_like_a_labels_subject_earns_that_label_alone() {
        let Subjects { points, gathered } = Subjects::kept();
        for ((word, says), gathered) in LABELS.iter().zip(&gathered) {
            let point = Point::new(&numbers(&points[gathered[0]]));
            assert_eq!(point.labels().collect::<Vec<_>>(), [*word], "{}", says[0]);
        }
        let garden = SUBJECTS.iter().position(|s| s.contains("garden")).expect("a garden");
        assert_eq!(Point::new(&numbers(&points[garden])).labels().count(), 0);
    }

    #[test]
    fn a_photo_like_nothing_earns_nothing() {
        assert_eq!(Point::new(&[0.0; WIDTH]).labels().count(), 0, "every subject alike");
        assert_eq!(words(0b11).collect::<Vec<_>>(), ["baby", "birthday"]);
    }

    /// Writes the subjects' points into `labels.bin`.
    fn write(points: &[Point]) {
        let mut bytes = fingerprint().to_vec();
        for point in points {
            point.record(&mut bytes);
        }
        let file = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/points/labels.bin");
        std::fs::write(file, bytes).expect("written");
    }

    /// The kept points are those the text half of the model gives, when
    /// `SIN_CLIP_MODEL` and `SIN_CLIP_VOCABULARY` name its files; with
    /// `SIN_WRITE_LABELS` set they are written again. Reading is slow
    /// without optimisation, so only each label's first subject is read:
    /// the fingerprint already tells when the subjects changed.
    #[test]
    fn the_kept_points_are_the_models() {
        let (Some(model), Some(vocabulary)) =
            (std::env::var_os("SIN_CLIP_MODEL"), std::env::var_os("SIN_CLIP_VOCABULARY"))
        else {
            return;
        };
        let vocabulary = std::fs::read(vocabulary).expect("vocabulary");
        let reader = sin_clip::Reader::open(Path::new(&model), &vocabulary).expect("text half");
        let read = |say: &str| Point::bare(&reader.read(say));
        if std::env::var_os("SIN_WRITE_LABELS").is_some() {
            return write(&SUBJECTS.iter().map(|say| read(say)).collect::<Vec<_>>());
        }
        let Subjects { points, gathered } = Subjects::kept();
        for gathered in &gathered {
            let (kept, fresh) = (&points[gathered[0]], read(SUBJECTS[gathered[0]]));
            let (kept, own) = (kept.alike(&fresh), fresh.alike(&fresh));
            assert!(
                (kept - own).abs() < 0.001,
                "{}: write labels.bin again",
                SUBJECTS[gathered[0]]
            );
        }
    }
}
