use sin_core::Person;

use super::*;

#[test]
fn a_newer_record_keeps_its_own_stars_and_takes_in_tags_and_people() {
    let face = |name: &str| Face { name: name.to_owned(), area: None };
    let tags = |names: &[&str]| names.iter().filter_map(|name| Tag::parse(name)).collect();
    let newer = Meta {
        rating: Rating::new(4).expect("stars"),
        caption: Some("New".to_owned()),
        tags: tags(&["Trip"]),
        people: vec![face("Ann")],
        ..Meta::default()
    };
    let older = Meta {
        rating: Rating::new(1).expect("stars"),
        caption: Some("Old".to_owned()),
        tags: tags(&["Beach", "Trip"]),
        people: vec![face("ann"), face("Bob")],
        ..Meta::default()
    };
    let merged = newer.merged(&older);
    assert_eq!((merged.rating.stars(), merged.caption.as_deref()), (4, Some("New")));
    assert_eq!(merged.tags, tags(&["Beach", "Trip"]));
    assert_eq!(merged.people, [face("Ann"), face("Bob")]);
}

#[test]
fn a_photo_without_a_sidecar_starts_with_what_it_says() {
    let said = Said {
        stars: 9,
        rejected: true,
        label: Some("green".to_owned()),
        tags: vec!["Places|Paris".to_owned(), " ".to_owned()],
        caption: Some("  At the tower ".to_owned()),
        people: vec![Person { name: "Ann".to_owned(), area: Some([1, 2, 3, 4]) }],
        creator: Some(String::new()),
        copyright: Some("\u{a9} Ann".to_owned()),
        edits: vec![("Exposure2012".to_owned(), "+1.00".to_owned())],
    };
    let meta = Meta::told(&said);
    assert_eq!(meta.rating.stars(), 5, "more stars than five are five");
    assert_eq!((meta.flag, meta.label), (Flag::Rejected, Some(Label::Green)));
    assert_eq!(meta.tags.iter().map(Tag::as_str).collect::<Vec<_>>(), ["Places/Paris"]);
    assert_eq!(meta.caption.as_deref(), Some("At the tower"));
    let ann = Face { name: "Ann".to_owned(), area: Some(Area { x: 1, y: 2, w: 3, h: 4 }) };
    assert_eq!(meta.people, [ann]);
    assert_eq!((meta.creator, meta.copyright.as_deref()), (None, Some("\u{a9} Ann")));
    assert_eq!(meta.develop.exposure, 66, "Lightroom's stop of exposure");
}

#[test]
fn a_photo_saying_nothing_starts_with_nothing() {
    assert!(Meta::told(&Said::default()).is_empty());
}

#[test]
fn ratings_stop_at_five() {
    assert_eq!(Rating::new(5).map(Rating::stars), Some(5));
    assert_eq!(Rating::new(6), None);
}

#[test]
fn labels_parse_their_own_names_in_any_case() {
    for label in Label::ALL {
        assert_eq!(Label::parse(&label.name().to_uppercase()), Some(label));
    }
    assert_eq!(Label::parse("Mauve"), None);
}

#[test]
fn rotations_wrap_and_refuse_odd_angles() {
    assert_eq!(Rotation::quarter_turns(5).degrees(), 90);
    assert_eq!(Rotation::from_degrees(-90), Some(Rotation::quarter_turns(3)));
    assert_eq!(Rotation::from_degrees(45), None);
    assert_eq!(Rotation::quarter_turns(3).then(Rotation::quarter_turns(2)).turns(), 1);
}

#[test]
fn points_turn_with_the_photo_and_back() {
    let right = Rotation::quarter_turns(1);
    assert_eq!(right.turn_point((0.0, 0.0)), (1.0, 0.0), "top left goes to top right");
    assert_eq!(Rotation::quarter_turns(2).turn_point((0.25, 0.0)), (0.75, 1.0));
    assert_eq!(Rotation::quarter_turns(3).turn_point((0.0, 0.25)), (0.25, 1.0));
    for turns in 0..4 {
        let rotation = Rotation::quarter_turns(turns);
        for point in [(0.0, 0.0), (1.0, 0.0), (0.25, 0.75)] {
            assert_eq!(rotation.unturn_point(rotation.turn_point(point)), point, "{turns}");
        }
    }
}

#[test]
fn tags_normalise_both_separators_and_know_their_family() {
    let tag = Tag::parse(" Places | France/ Paris ").expect("tag");
    assert_eq!(tag.as_str(), "Places/France/Paris");
    assert_eq!((tag.leaf(), tag.depth()), ("Paris", 3));
    assert_eq!(tag.joined('|'), "Places|France|Paris");
    let parent = tag.parent().expect("parent");
    assert!(tag.is_within(&parent) && !parent.is_within(&tag));
    assert!(!Tag::parse("Places/Franc").expect("tag").is_within(&parent));
    assert_eq!(Tag::parse(" / | "), None);
    assert_eq!(tag.to_string(), "Places/France/Paris");
}

#[test]
fn areas_round_trip_through_fractions_and_refuse_nonsense() {
    let area = Area::from_fractions(0.5, 0.25, 0.1, 0.2).expect("area");
    assert_eq!(area, Area { x: 5000, y: 2500, w: 1000, h: 2000 });
    let back =
        area.fractions().iter().zip([0.5, 0.25, 0.1, 0.2]).all(|(a, b)| (a - b).abs() < 1e-12);
    assert!(back);
    assert_eq!(Area::from_fractions(1.5, 0.0, 0.0, 0.0), None);
    assert_eq!(Area::from_fractions(f64::NAN, 0.0, 0.0, 0.0), None);
}

#[test]
fn edits_change_only_what_they_name() {
    let tag = Tag::parse("Trips/Rome").expect("tag");
    let meta = Edit::AddTag(tag).applied(&Meta::default());
    let meta = Edit::Rate(Rating::new(4).expect("rating")).applied(&meta);
    let meta = Edit::Caption(Some("  hi ".into())).applied(&meta);
    assert_eq!(meta.rating.stars(), 4);
    assert_eq!(meta.caption.as_deref(), Some("hi"));
    let trimmed = Edit::RemoveTag(Tag::parse("Trips").expect("tag")).applied(&meta);
    assert!(trimmed.tags.is_empty());
    assert!(Edit::Caption(Some("  ".into())).applied(&meta).caption.is_none());
}

#[test]
fn people_are_added_once_and_removed_by_name() {
    let face = Face { name: " Ada ".into(), area: None };
    let meta = Edit::AddPerson(face.clone()).applied(&Meta::default());
    let meta = Edit::AddPerson(face).applied(&meta);
    assert_eq!(meta.names().into_iter().collect::<Vec<_>>(), ["Ada"]);
    assert!(meta.has_person("ada"));
    assert_eq!(Edit::RemovePerson("ADA".into()).applied(&meta).people, Vec::<Face>::new());
    let blank = Edit::AddPerson(Face { name: " ".into(), area: None });
    assert!(blank.applied(&Meta::default()).is_empty());
}

#[test]
fn the_remaining_edits_set_their_field() {
    let place = Place::try_new(1.0, 2.0, None);
    let edits = [
        Edit::Flag(Flag::Picked),
        Edit::Label(Some(Label::Blue)),
        Edit::Favorite(true),
        Edit::Place(place),
        Edit::Rotate(Rotation::quarter_turns(1)),
        Edit::Creator(Some(" Ann ".into())),
        Edit::Copyright(Some("\u{a9} Ann".into())),
    ];
    let meta = edits.iter().fold(Meta::default(), |meta, edit| edit.applied(&meta));
    assert_eq!(
        (meta.creator.as_deref(), meta.copyright.as_deref()),
        (Some("Ann"), Some("\u{a9} Ann"))
    );
    assert_eq!(meta.flag, Flag::Picked);
    assert_eq!(meta.label, Some(Label::Blue));
    assert!(meta.favorite && meta.place == place && meta.rotation.degrees() == 90);
}

#[test]
fn what_a_takeout_says_is_added_and_takes_nothing_off() {
    let taken = sin_core::LocalSecond::from_unix(9);
    let place = Place::try_new(48.0, 2.0, None);
    let told = |caption: &str| Extras {
        taken: Some(taken),
        place,
        caption: Some(caption.into()),
        ..Extras::new(true, ["ann", "Ben"], [])
    };
    let mut meta = Meta::default();
    meta.gain(&told("Sea"));
    assert_eq!((meta.favorite, meta.taken, meta.place), (true, Some(When::At(taken)), place));
    assert_eq!((meta.caption.as_deref(), meta.names()), (Some("Sea"), ["Ben", "ann"].into()));
    let before = meta.clone();
    meta.gain(&told("Lake"));
    meta.gain(&Extras::default());
    assert_eq!(meta, before, "what it has stays");
}

#[test]
fn a_photo_in_googles_bin_is_rejected_unless_the_user_said_otherwise() {
    let binned = Extras { is_trashed: true, ..Extras::default() };
    let after = |flag: Flag, extras: &Extras| {
        let mut meta = Meta { flag, ..Meta::default() };
        meta.gain(extras);
        meta.flag
    };
    assert_eq!(after(Flag::Unflagged, &binned), Flag::Rejected);
    assert_eq!(after(Flag::Picked, &binned), Flag::Picked);
    assert_eq!(after(Flag::Unflagged, &Extras::default()), Flag::Unflagged);
}
