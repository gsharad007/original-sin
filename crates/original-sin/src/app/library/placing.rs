//! Where a photo was taken, typed or pasted as degrees.

use sin_catalog::Edit;
use sin_core::Place;

use super::edit::{Field, Msg};
use super::{Cmd, Library};

const HOW: &str = "Type a latitude from -90 to 90 and a longitude from -180 to 180, or paste both \
    into one field, such as 48.8584, 2.2945.";

impl Library {
    /// Puts the photos edited where the two fields say, or says how to fill
    /// them in.
    pub(super) fn place_from_drafts(&mut self) -> Vec<Cmd> {
        let fields = (self.draft(Field::Latitude), self.draft(Field::Longitude));
        let Some(place) = typed(fields) else {
            self.notice = Some(format!("That is not a place. {HOW}"));
            return Vec::new();
        };
        *self.draft_mut(Field::Latitude) = shown(place.latitude());
        *self.draft_mut(Field::Longitude) = shown(place.longitude());
        self.edit(Msg::Apply(Edit::Place(Some(place))))
    }
}

/// Degrees as the fields show them.
pub(super) fn shown(degrees: f64) -> String {
    format!("{degrees:.6}")
}

/// The place in the two fields, either of which may hold both numbers.
fn typed((latitude, longitude): (&str, &str)) -> Option<Place> {
    let both = pair(latitude).or_else(|| pair(longitude));
    let (latitude, longitude) = both.or_else(|| degrees(latitude).zip(degrees(longitude)))?;
    Place::try_new(latitude, longitude, None)
}

/// Both numbers, as maps give them. A comma alone may be a decimal one.
fn pair(text: &str) -> Option<(f64, f64)> {
    let text = text.trim().trim_start_matches('(').trim_end_matches(')');
    let by_comma = || text.contains('.').then(|| text.split_once(',')).flatten();
    let (latitude, longitude) = text
        .split_once(", ")
        .or_else(|| text.split_once(';'))
        .or_else(by_comma)
        .or_else(|| text.split_once(char::is_whitespace))?;
    degrees(latitude).zip(degrees(longitude))
}

/// Degrees as `48.8584`, `48,8584` or `48.8584\u{b0} N`.
fn degrees(text: &str) -> Option<f64> {
    let text = text.trim().to_uppercase().replace('\u{2212}', "-").replace(',', ".");
    let (number, sign) = text.strip_suffix(['S', 'W']).map_or_else(
        || (text.strip_suffix(['N', 'E']).unwrap_or(&text), 1.0),
        |number| (number, -1.0),
    );
    let number = number.trim().trim_end_matches('\u{b0}');
    number.parse::<f64>().ok().map(|degrees| degrees * sign)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::library::testing::library;

    fn put(latitude: &str, longitude: &str) -> Library {
        let mut library = library(&["a.jpg"]);
        for (field, text) in [(Field::Latitude, latitude), (Field::Longitude, longitude)] {
            drop(library.edit(Msg::Draft(field, text.into())));
        }
        drop(library.edit(Msg::Commit(Field::Latitude)));
        library
    }

    fn place(library: &Library) -> Option<Place> {
        library.catalog.entries()[0].meta.place
    }

    #[test]
    fn places_are_typed_apart_or_pasted_whole_into_either_field() {
        let paris = Place::try_new(48.8584, 2.2945, None);
        let whole = [
            "48.8584, 2.2945",
            "48.8584,2.2945",
            "(48.8584; 2.2945)",
            "48,8584 2,2945",
            "48.8584\u{b0} N, 2.2945\u{b0} E",
        ];
        for text in whole {
            assert_eq!(place(&put(text, "")), paris, "{text}");
            assert_eq!(place(&put("1.5", text)), paris, "{text}");
        }
        let library = put("48,8584", "2.2945");
        assert_eq!(place(&library), paris);
        assert_eq!(library.draft(Field::Latitude), "48.858400");
        let south = Place::try_new(-33.8568, -70.5, None);
        assert_eq!(place(&put("33.8568 S, 70.5 w", "")), south);
        assert_eq!(place(&put("\u{2212}33.8568", "-70.5")), south);
    }

    #[test]
    fn what_is_no_place_is_told() {
        for (latitude, longitude) in [("north", "2"), ("48.85", ""), ("95, 2", ""), ("", "")] {
            let library = put(latitude, longitude);
            assert_eq!(place(&library), None);
            assert!(library.notice.as_deref().is_some_and(|told| told.contains("paste both")));
            assert_eq!(library.draft(Field::Latitude), latitude, "left to be put right");
        }
    }
}
