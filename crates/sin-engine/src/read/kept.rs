//! What an older version kept of a file, made whole with what is read now.

use sin_core::Facts;

/// What was kept of a photo, with what is found in it now where nothing
/// was known.
pub(super) fn completed(kept: Facts, found: Facts) -> Facts {
    Facts {
        local: kept.local.or(found.local),
        fraction: kept.fraction.or(found.fraction),
        utc: kept.utc.or(found.utc),
        shape: found.shape.or(kept.shape),
        camera: found.camera.or(kept.camera),
        place: kept.place.or(found.place),
        said: kept.said.or(found.said),
        shot: found.shot,
        clip: found.clip,
        cut_short: found.cut_short,
        ..kept
    }
}

/// What an older version kept of a Takeout's file without what may be only
/// what the Takeout says of it.
pub(super) fn unmixed(kept: Facts) -> Facts {
    let utc = kept.utc.filter(|_| !kept.is_photo());
    Facts { utc, place: None, ..kept }
}

/// The facts of a video an older version kept, without the time that is
/// only what the Takeout says.
pub(super) fn untold(facts: Facts) -> Facts {
    let googles = facts.google.as_ref().and_then(|google| google.taken);
    let utc = facts.utc.filter(|utc| facts.is_photo() || Some(*utc) != googles);
    Facts { utc, ..facts }
}

#[cfg(test)]
mod tests {
    use sin_core::{ContentHash, Dimensions, Fraction, MediaKind, Place, Said, UtcSecond};

    use super::*;

    #[test]
    fn what_was_kept_of_a_photo_is_completed_with_what_is_found_now() {
        let bare =
            || Facts::bare("a.jpg".into(), MediaKind::Photo, ContentHash::from_bytes([1; 32]));
        let clip = Some(ContentHash::from_bytes([2; 32]));
        let all = completed(bare(), Facts { clip, cut_short: true, ..bare() });
        assert_eq!((all.clip, all.cut_short), (clip, true));
    }
    #[test]
    fn what_is_found_fills_in_what_was_not_known_and_what_was_known_stays() {
        let bare =
            || Facts::bare("a.jpg".into(), MediaKind::Photo, ContentHash::from_bytes([1; 32]));
        let of = |at: u8| Facts {
            fraction: Some(Fraction::from_thousandths(at.into())),
            utc: Some(UtcSecond::from_unix(at.into())),
            shape: Dimensions::try_new(at.into(), 1),
            place: Place::try_new(at.into(), 1.0, None),
            said: Some(Box::new(Said { stars: at, ..Said::default() })),
            ..bare()
        };
        let known = |facts: Facts| {
            (facts.fraction, facts.utc, facts.shape, facts.place, facts.said.map(|said| said.stars))
        };
        assert_eq!(known(completed(bare(), of(2))), known(of(2)));
        assert_eq!(known(completed(of(1), bare())), known(of(1)));
        let (kept, found) = (known(of(1)), known(of(2)));
        let both = (kept.0, kept.1, found.2, kept.3, kept.4);
        assert_eq!(known(completed(of(1), of(2))), both, "only the size is taken anew");
    }
}
