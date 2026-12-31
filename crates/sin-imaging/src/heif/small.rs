//! The small picture phones keep in a HEIC file beside the whole photo.

use heic_rs::context::Context;
use heic_rs::meta::iref::{RefKind, sources};
use heic_rs::props::{ItemProps, Transform};
use heic_rs::{PixelLayout, color, decode, hevc, transform};
use image::DynamicImage;

use super::{MOST_PIXELS, pixels};
use crate::colour;

/// The photo as the small picture kept in its file shows it, if there is one
/// no less than `side` across that is surely the same photo: of its shape,
/// turned as it is and in its colours.
#[must_use]
pub fn small(bytes: &[u8], side: u32) -> Option<DynamicImage> {
    let context = Context::open(bytes).ok()?;
    let whole = Some(context.meta.primary).filter(|&item| is_opaque(&context, item))?;
    let kept = sources(&context.meta.refs, whole, RefKind::Thmb);
    let whole = Seen::of(&context, whole)?;
    let seen = kept.into_iter().filter_map(|item| Some((item, Seen::of(&context, item)?)));
    let mut fitting = seen.filter(|(_, small)| small.shows(&whole, side));
    fitting.find_map(|(item, small)| drawn(&small.props, &context.item_data(item).ok()?))
}

fn is_opaque(context: &Context<'_>, item: u32) -> bool {
    matches!(context.alpha_item(item), Ok(None))
}

/// A picture of the file and what the file says of it.
struct Seen<'a> {
    size: (u32, u32),
    profile: Option<&'a [u8]>,
    props: ItemProps<'a>,
}

impl<'a> Seen<'a> {
    fn of(context: &Context<'a>, item: u32) -> Option<Self> {
        let props = context.props(item).ok()?;
        let size = context.coded_size(item, &props).ok()?;
        // WHY: colours told by code points are left to the whole photo's decoders, which differ in what they make of them
        let told = context.declared_nclx(item).ok()?.map_or(1, |told| told.primaries);
        let profile = context.declared_icc(item).ok()?;
        (profile.is_some() || matches!(told, 1 | 2)).then_some(Self { size, profile, props })
    }

    /// Whether this is `whole` made smaller, and no less than `side` across.
    fn shows(&self, whole: &Self, side: u32) -> bool {
        let [across, down] = [(self.size.0, whole.size.1), (self.size.1, whole.size.0)]
            .map(|(one, other)| u64::from(one) * u64::from(other));
        let is_cut = |step: &Transform| matches!(step, Transform::Crop(_));
        self.size.0.max(self.size.1) >= side
            && across.abs_diff(down) <= u64::from(whole.size.0.max(whole.size.1))
            && self.props.transforms == whole.props.transforms
            && !self.props.transforms.iter().any(is_cut)
            && self.profile == whole.profile
    }
}

/// The picture coded in `data`, turned as its properties say, in sRGB.
fn drawn(props: &ItemProps<'_>, data: &[u8]) -> Option<DynamicImage> {
    let coding = props.hvcc.as_ref()?;
    let sets = coding.parameter_sets();
    let frame = hevc::decode_still(&sets, &coding.split_nals(data).ok()?).ok()?;
    let colours = decode::pick_nclx(props.nclx, hevc::video_signal(&sets).ok()?);
    let picture = color::convert(&frame, None, colours, PixelLayout::Rgb8, MOST_PIXELS, Some(1));
    let picture = pixels(transform::apply_all(picture.ok()?, &props.transforms).ok()?)?;
    let profile = props.icc.map(|profile| colour::Source::Profile(profile.to_vec()));
    Some(colour::into_srgb(picture, profile.as_ref()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 640 x 480 gradient with a red block, and a picture of it 320 across.
    const THUMBED: &[u8] = include_bytes!("../../tests/fixtures/thumbed.heic");
    const TURNED: &[u8] = include_bytes!("../../tests/fixtures/turned.heic");
    /// 256 by 128 pixels, half of them see-through, and a picture of it 128 across.
    const CLEAR: &[u8] = include_bytes!("../../tests/fixtures/clear.heic");

    #[test]
    fn the_small_picture_kept_in_a_file_shows_the_photo() {
        let small = small(THUMBED, 256).expect("one is kept").to_rgb8();
        assert_eq!(small.dimensions(), (320, 240));
        let whole = super::super::decode(THUMBED).expect("decodes");
        let whole = whole.thumbnail_exact(320, 240).to_rgb8();
        let apart = small.iter().zip(whole.iter()).map(|(a, b)| u64::from(a.abs_diff(*b)));
        let average = apart.sum::<u64>() / u64::try_from(small.len()).expect("few");
        assert!(average < 3, "{average} levels apart");
    }

    #[test]
    fn one_too_small_or_missing_is_not_used() {
        assert!(small(THUMBED, 321).is_none(), "320 across is not enough");
        assert!(small(TURNED, 1).is_none(), "none is kept");
        let clear = Context::open(CLEAR).expect("opens");
        assert_eq!(sources(&clear.meta.refs, clear.meta.primary, RefKind::Thmb).len(), 1);
        assert!(small(CLEAR, 1).is_none(), "it says nothing of what is see-through");
        assert!(small(b"not a picture", 1).is_none());
        assert!(small(&THUMBED[..THUMBED.len() / 2], 1).is_none(), "cut short");
    }

    #[test]
    fn a_picture_unlike_the_photo_is_not_taken_for_it() {
        let seen = |size, transforms: &[Transform], profile| Seen {
            size,
            profile,
            props: ItemProps { transforms: transforms.to_vec(), ..ItemProps::default() },
        };
        let turn = [Transform::Rotate(heic_rs::Rotation::Ccw270)];
        let whole = seen((4032, 3024), &turn, Some(&[1]));
        assert!(seen((320, 240), &turn, Some(&[1])).shows(&whole, 320));
        assert!(!seen((320, 240), &turn, Some(&[1])).shows(&whole, 321), "too small");
        assert!(!seen((240, 320), &turn, Some(&[1])).shows(&whole, 256), "of another shape");
        assert!(!seen((320, 240), &[], Some(&[1])).shows(&whole, 256), "not turned");
        assert!(!seen((320, 240), &turn, None).shows(&whole, 256), "in other colours");
    }
}
