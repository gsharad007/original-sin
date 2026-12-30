use std::path::{Path, PathBuf};

use sin_core::{Camera, ContentHash, Dimensions, Facts, LocalSecond, MediaKind, Place, Shot};

use super::tokens::{Token, tokens};
use super::*;
use crate::entry::PlaceName;
use crate::meta::{Face, Label, Meta, Rating, Rotation, Tag};

#[test]
fn plain_words_are_a_description_and_the_rest_filters() {
    let query = Query::parse("Kids on a \"sandy beach\" year:2023 -rome #holiday");
    assert_eq!(query.words(), "kids on a sandy beach");
    let filters = query.without_words();
    assert_eq!(filters, Query::parse("year:2023 -rome #holiday"));
    assert_eq!(filters.words(), "");
}

fn facts() -> Facts {
    let bare = Facts::bare(
        PathBuf::from("Holidays/Rome/IMG_1.jpg"),
        MediaKind::Photo,
        ContentHash::from_bytes([0; 32]),
    );
    Facts {
        camera: Camera::parse("Pixel 8"),
        local: LocalSecond::parse_exif("2023:05:14 09:00:00"),
        bytes: 5 << 20,
        shape: Dimensions::try_new(4000, 3000),
        shot: Some(Box::new(Shot {
            lens: Some("Sigma 35mm".into()),
            iso: Some(800),
            aperture: Some(2.8),
            exposure: Some(1.0 / 250.0),
            focal: Some(35.0),
            turned: false,
        })),
        ..bare
    }
}

fn entry() -> Entry {
    let meta = Meta {
        rating: Rating::new(4).expect("rating"),
        label: Some(Label::Red),
        favorite: true,
        tags: ["Sunset", "Family/Kids"].iter().filter_map(|t| Tag::parse(t)).collect(),
        people: vec![Face { name: "Ada King".into(), area: None }],
        place: Place::try_new(41.9, 12.5, None),
        ..Meta::default()
    };
    let mut entry = Entry::new(facts(), meta);
    entry.place_name = Some(PlaceName { city: "Rome".into(), country: "Italy".into() }.into());
    entry.things = vec!["dog".into(), "Golden retriever".into()];
    entry.writing = vec!["bakery".into(), "1987".into()];
    entry.quality = Some(crate::Quality { sharpness: 5, faces: 1, eyes_closed: 1 });
    entry
}

fn hits(query: &str) -> bool {
    let mut albums = Albums::default();
    albums.add("Best of 2023", [Path::new("Holidays/Rome/IMG_1.jpg")]);
    Query::parse(query).matches(&entry(), &albums)
}

const MATCHING: &str = "|rome|img_1|#sun|tag:kids|@ada|person:king|rating>=4|rating>3|stars:4|\
    rating<=4|rating<5|rating=4|label:red|is:fav|is:geotagged|is:photo|is:tagged|is:people|\
    is:dated|camera:pixel|year:2023|date:2023-05-14|after:2023-05-01|before:2023-06-01|\
    in:holidays|album:best|place:italy|\"ada king\" is:fav|-is:video|-#private|thing:dog|\
    thing:retriever|shows:\"golden retriever\"|retriever|text:bakery|says:bake|reads:1987|bakery|\
    is:blurry|is:blinking|is:eyes-closed|iso:800|iso>=800|iso:400..1600|f:2.8|aperture<=2.8|\
    shutter:1/250|shutter<1/100|exposure<0.01s|mm:35|focal:24mm..70mm|width:4000|height<4000|\
    mp:12|size:5mb|size>4900kb|size<1gb|lens:sigma|type:jpg|type:jpeg|is:landscape|-is:raw|\
    date:2022..2023|date:2023-05-14..2023-05-14|date:2023-01..2023-05|OR rome|rome OR|\
    paris OR rome|rome OR paris|#beach OR @bob OR rome|(paris rome) OR (rome #sun)|(rome)|\
    -(paris OR spain)|rome (paris OR italy) is:fav|(rome (paris OR (italy|\"OR\" OR rome|()";

const MISSING: &str = "paris|#beach|@bob|rating>4|rating<4|label:blue|is:pick|is:reject|\
    is:video|is:captioned|camera:canon|year:2022|after:2023-06-01|before:2023-05-01|in:work|\
    album:worst|place:spain|-rome|-is:fav|foo:bar|thing:cat|thing:do|-thing:dog|\
    text:bread|-text:bakery|-is:blurry|-is:blink|iso:100|iso<800|iso:900..1000|f>2.8|mm:50|\
    shutter>1/250|shutter:1/0|width<height|size>5mb|lens:canon|type:raw|is:raw|is:portrait|\
    is:edited|is:copy|caption:rome|date:2020..2022|paris OR spain|rome (paris OR spain)|\
    -(paris OR rome)|(rome) paris|\"rome OR\"|or paris";

#[test]
fn every_filter_finds_the_photo_it_describes() {
    for query in MATCHING.split('|') {
        assert!(hits(query), "{query} should match");
    }
}

#[test]
fn every_filter_rejects_a_photo_it_does_not_describe() {
    for query in MISSING.split('|') {
        assert!(!hits(query), "{query} should not match");
    }
}

#[test]
fn unknown_keys_and_values_fall_back_to_plain_words() {
    assert_eq!(Query::parse("label:mauve"), Query::parse("label:mauve"));
    assert!(!hits("label:mauve"));
    assert!(!hits("is:sleepy"));
    assert!(!hits("rating>=x"));
    assert!(Query::parse("  ").is_empty());
    assert!(Query::parse("() -() OR").is_empty());
    assert_eq!(Query::parse("- # @ tag: iso:high").words(), "- # @ tag: iso:high");
}

#[test]
fn quotes_keep_phrases_together() {
    let word = |text: &str| Token::Word(text.to_owned());
    assert_eq!(tokens("a \"b c\" d"), [word("a"), word("b c"), word("d")]);
    assert_eq!(tokens("tag:\"new york\""), [word("tag:new york")]);
    assert_eq!(tokens("img(1).jpg"), [word("img(1).jpg")], "a bracket in a name");
    let bracket = [Token::Open(true), word("a"), Token::Or, word("b"), Token::Close];
    assert_eq!(tokens("-(a OR b)"), bracket);
}

/// Brackets within brackets without end are read without running out of
/// room.
#[test]
fn a_thousand_brackets_are_read() {
    assert!(Query::parse(&"(".repeat(100_000)).is_empty());
    assert!(!Query::parse(&"(a ".repeat(100_000)).is_empty());
}

#[test]
fn a_turned_photo_is_upright() {
    let mut entry = entry();
    let upright = Query::parse("is:portrait width:3000 height:4000");
    entry.meta.rotation = Rotation::quarter_turns(1);
    assert!(upright.matches(&entry, &Albums::default()));
    entry.facts.shot = Some(Box::new(Shot { turned: true, ..Shot::default() }));
    assert!(!upright.matches(&entry, &Albums::default()), "turned twice over");
    entry.meta.rotation = Rotation::default();
    assert!(upright.matches(&entry, &Albums::default()));
}

#[test]
fn another_word_for_a_keyword_finds_it_and_all_nested_in_it() {
    let mut albums = Albums::default();
    albums.set_synonyms(&Tag::parse("Family").expect("tag"), "Clan, relatives");
    let finds = |query: &str| Query::parse(query).widened(&albums).matches(&entry(), &albums);
    for query in ["relatives", "#clan", "tag:relative", "rome clan", "(paris OR clan)"] {
        assert!(finds(query), "{query}");
        assert!(!hits(query), "{query} without the other words");
    }
    assert!(!finds("-clan") && !finds("cousins"));
}

#[test]
fn a_relative_is_found_by_whose_they_are() {
    let mut albums = Albums::default();
    let ben = crate::Relatives { children: "Ada King".into(), ..Default::default() };
    albums.relate("Ben", &ben);
    let finds = |query: &str| Query::parse(query).widened(&albums).matches(&entry(), &albums);
    assert!(finds("children:ben") && finds("family:ben") && finds("rome -parents:ada"));
    assert!(!finds("parents:ada") && !finds("children:zoe") && !hits("children:ben"));
}

#[test]
fn an_entry_without_a_date_fails_date_filters() {
    let mut entry = entry();
    entry.facts.local = None;
    let albums = Albums::default();
    for query in ["date:2023", "after:2000-01-01", "before:2100-01-01", "is:dated"] {
        assert!(!Query::parse(query).matches(&entry, &albums), "{query}");
    }
}
