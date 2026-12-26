use sin_core::Place;

use super::found::{flag_of, is_true, rational};
use super::*;
use crate::Entry;
use crate::meta::{Area, Face, Flag, Label, Rating, Rotation, Tag};

mod dates;
mod making;
mod whole;

#[expect(clippy::too_many_lines, reason = "one line per field")]
fn rich() -> Meta {
    Meta {
        rating: Rating::new(4).expect("rating"),
        flag: Flag::Picked,
        label: Some(Label::Green),
        favorite: true,
        tags: ["Places/France/Paris", "sunset", "A & B"]
            .iter()
            .filter_map(|t| Tag::parse(t))
            .collect(),
        caption: Some("Dinner <with> \"friends\"".into()),
        place: Place::try_new(48.856_614, -2.352_222, Some(-35.5)),
        rotation: Rotation::quarter_turns(3),
        people: vec![
            Face { name: "Ada".into(), area: Area::from_fractions(0.5, 0.4, 0.1, 0.2) },
            Face { name: "Bob".into(), area: None },
        ],
        taken: crate::when::said("2023-07-14 21:30:05"),
        develop: developed(),
        creator: Some("Ann Lee; Bo".into()),
        copyright: Some("\u{a9} 2023 Ann Lee".into()),
        note: Some("Crop <left>\nand brighter".into()),
    }
}

fn developed() -> crate::develop::Develop {
    crate::develop::Develop {
        crop: crate::develop::Crop::new(0.1, 0.1, 0.9, 0.9),
        straighten: 15,
        sharpen: 30,
        ..crate::develop::Develop::default()
    }
}

#[test]
fn everything_we_write_reads_back() {
    let written = write(None, &rich());
    assert_eq!(read(&written), rich());
}

fn photo(name: &str, meta: Meta) -> Entry {
    let content = sin_core::ContentHash::from_bytes([name.len().to_le_bytes()[0]; 32]);
    let facts = sin_core::Facts {
        local: crate::when::parse("2023-07-14 21:30:05").filter(|_| meta.creator.is_some()),
        ..sin_core::Facts::bare(name.into(), sin_core::MediaKind::Photo, content)
    };
    Entry::new(facts, meta)
}

#[test]
fn a_copy_says_who_made_it_and_when_but_where_only_if_asked() {
    let entry = photo("a.jpg", rich());
    let copy = read(&for_copy(&entry, false).expect("a packet"));
    assert_eq!((copy.creator, copy.copyright), (rich().creator, rich().copyright));
    assert_eq!((copy.caption, copy.tags, copy.taken), (rich().caption, rich().tags, rich().taken));
    assert!(copy.place.is_none() && copy.people.is_empty() && !copy.favorite);
    assert_eq!(copy.develop, crate::develop::Develop::default());
    assert_eq!(read(&for_copy(&entry, true).expect("a packet")).place, rich().place);
    assert_eq!(for_copy(&photo("b.jpg", Meta::default()), true), None);
}

#[test]
fn creators_are_kept_in_order_and_a_copyright_marks_the_photo() {
    let written = write(None, &rich());
    assert!(written.contains("<rdf:li>Ann Lee</rdf:li><rdf:li>Bo</rdf:li>"), "{written}");
    assert!(written.contains("xmpRights:Marked=\"True\""));
    let other = concat!(
        r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:creator><rdf:Seq><rdf:li>Ann</rdf:li><rdf:li>Bo</rdf:li></rdf:Seq></dc:creator><dc:rights><rdf:Alt><rdf:li xml:lang="x-default">"#,
        "\u{a9}",
        r#" Ann</rdf:li></rdf:Alt></dc:rights></rdf:Description></rdf:RDF></x:xmpmeta>"#
    );
    let meta = read(other);
    assert_eq!(
        (meta.creator.as_deref(), meta.copyright.as_deref()),
        (Some("Ann; Bo"), Some("\u{a9} Ann"))
    );
}

#[test]
fn an_empty_meta_writes_a_valid_but_empty_packet() {
    let written = write(None, &Meta::default());
    assert!(xml::parse(&written).is_some());
    assert!(read(&written).is_empty());
}

#[test]
fn foreign_properties_survive_a_rewrite() {
    let foreign = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:darktable="http://darktable.sf.net/" xmlns:xmp="http://ns.adobe.com/xap/1.0/" darktable:xmp_version="5" xmp:Rating="2"><darktable:history><rdf:Seq><rdf:li darktable:operation="exposure"/></rdf:Seq></darktable:history></rdf:Description></rdf:RDF></x:xmpmeta>"#;
    let written = write(Some(foreign), &rich());
    assert!(written.contains(r#"darktable:xmp_version="5""#));
    assert!(written.contains(r#"<rdf:li darktable:operation="exposure"/>"#));
    assert!(!written.contains(r#"xmp:Rating="2""#));
    assert_eq!(read(&written), rich());
    let cleared = write(Some(&written), &Meta::default());
    assert!(cleared.contains("darktable:history") && read(&cleared).is_empty());
}

#[test]
fn a_rewrite_does_not_pile_up_descriptions() {
    let once = write(None, &rich());
    let twice = write(Some(&once), &rich());
    assert_eq!(once, twice);
}

#[test]
fn garbage_is_replaced_by_a_fresh_packet() {
    let written = write(Some("<<< not xml"), &rich());
    assert_eq!(read(&written), rich());
    assert!(read("<<< not xml").is_empty());
    let other_root = write(Some("<html/>"), &rich());
    assert!(!other_root.contains("html"));
}

#[test]
fn lightroom_style_element_properties_are_read() {
    let packet = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:xmp="http://ns.adobe.com/xap/1.0/" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:lr="http://ns.adobe.com/lightroom/1.0/" xmlns:exif="http://ns.adobe.com/exif/1.0/"><xmp:Rating>-1</xmp:Rating><dc:subject><rdf:Bag><rdf:li>Paris</rdf:li><rdf:li>Places</rdf:li><rdf:li>dog</rdf:li></rdf:Bag></dc:subject><lr:hierarchicalSubject><rdf:Bag><rdf:li>Places|Paris</rdf:li></rdf:Bag></lr:hierarchicalSubject><dc:description><rdf:Alt><rdf:li xml:lang="fr">Bonjour</rdf:li><rdf:li xml:lang="x-default">Hello</rdf:li></rdf:Alt></dc:description><exif:GPSLatitude>51,30,0N</exif:GPSLatitude><exif:GPSLongitude>0,7.5W</exif:GPSLongitude></rdf:Description></rdf:RDF></x:xmpmeta>"#;
    let meta = read(packet);
    assert_eq!(meta.flag, Flag::Rejected);
    assert_eq!(meta.rating.stars(), 0);
    let tags: Vec<_> = meta.tags.iter().map(Tag::as_str).collect();
    assert_eq!(tags, ["Places/Paris", "dog"]);
    assert_eq!(meta.caption.as_deref(), Some("Hello"));
    let place = meta.place.expect("place");
    assert!((place.latitude() - 51.5).abs() < 1e-6 && (place.longitude() + 0.125).abs() < 1e-6);
}

#[test]
fn picasa_style_regions_with_attributes_are_read() {
    let packet = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:mwg-rs="http://www.metadataworkinggroup.com/schemas/regions/" xmlns:stArea="http://ns.adobe.com/xmp/sType/Area#"><mwg-rs:Regions rdf:parseType="Resource"><mwg-rs:RegionList><rdf:Bag><rdf:li><rdf:Description mwg-rs:Name="Cy" mwg-rs:Type="Face"><mwg-rs:Area stArea:x="0.25" stArea:y="0.5" stArea:w="0.1" stArea:h="0.1"/></rdf:Description></rdf:li><rdf:li><rdf:Description mwg-rs:Name="Pet" mwg-rs:Type="Pet"/></rdf:li></rdf:Bag></mwg-rs:RegionList></mwg-rs:Regions></rdf:Description></rdf:RDF></x:xmpmeta>"#;
    let meta = read(packet);
    assert_eq!(meta.people.len(), 1);
    assert_eq!(meta.people[0].name, "Cy");
    assert_eq!(meta.people[0].area, Area::from_fractions(0.25, 0.5, 0.1, 0.1));
}

/// Regions as digiKam writes them: a named face, an unnamed one, a pet, and
/// the size of the photo, under prefixes declared further out.
const REGIONS: &str = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"><rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"><rdf:Description rdf:about="" xmlns:m="http://www.metadataworkinggroup.com/schemas/regions/" xmlns:stArea="http://ns.adobe.com/xmp/sType/Area#" xmlns:stDim="http://ns.adobe.com/xap/1.0/sType/Dimensions#"><m:Regions rdf:parseType="Resource"><m:AppliedToDimensions stDim:w="4000" stDim:h="3000" stDim:unit="pixel"/><m:RegionList><rdf:Bag><rdf:li><rdf:Description m:Name="Cy" m:Type="Face"><m:Area stArea:x="0.25" stArea:y="0.5" stArea:w="0.1" stArea:h="0.1"/></rdf:Description></rdf:li><rdf:li><rdf:Description m:Type="Face"><m:Area stArea:x="0.75" stArea:y="0.5" stArea:w="0.1" stArea:h="0.1"/></rdf:Description></rdf:li><rdf:li><rdf:Description m:Name="Rex" m:Type="Pet"/></rdf:li></rdf:Bag></m:RegionList></m:Regions></rdf:Description></rdf:RDF></x:xmpmeta>"#;

#[test]
fn the_regions_of_other_tools_survive_a_rewrite() {
    let starred = Meta { rating: Rating::new(1).expect("rating"), ..read(REGIONS) };
    let written = write(Some(REGIONS), &starred);
    assert_eq!(read(&written), starred);
    for kept in [r#"stDim:w="4000""#, r#"stArea:x="0.75""#, r#"m:Name="Rex""#] {
        assert_eq!(written.matches(kept).count(), 1, "{kept} in {written}");
    }
    assert!(!written.contains("m:Name=\"Cy\"") && written.contains(">Cy<"), "{written}");
    let document = xml::parse(&written).expect("well formed");
    let names = document.root().expect("root").descendants();
    assert!(names.iter().all(|e| e.name.ns.is_some()), "every prefix is declared: {written}");
    assert_eq!(write(Some(&written), &starred), written, "nothing piles up");
    let nobody = write(Some(&written), &Meta::default());
    assert!(read(&nobody).is_empty() && nobody.contains(r#"m:Name="Rex""#), "{nobody}");
    assert!(!nobody.contains(">Cy<"), "a name taken off stays off");
}

#[test]
fn coordinates_parse_every_common_spelling() {
    assert_eq!(coordinate("12.5"), Some(12.5));
    assert_eq!(coordinate("10,30S"), Some(-10.5));
    assert!(coordinate("10,30,36W").is_some_and(|v| (v + 10.51).abs() < 1e-9));
    assert_eq!(coordinate("x,1N"), None);
    assert_eq!(coordinate(""), None);
    assert_eq!(coordinate_text(-10.5, 'N', 'S'), "10,30.000000S");
}

#[test]
fn odd_values_fall_back_to_defaults() {
    assert_eq!(rational("1/0"), None);
    assert_eq!(rational("35"), Some(35.0));
    assert_eq!(flag_of("maybe"), Flag::Unflagged);
    assert!(is_true(" YES ") && !is_true("no"));
}

#[test]
fn an_embedded_packet_is_found_inside_other_bytes() {
    let mut bytes = b"\xff\xd8junk".to_vec();
    bytes.extend_from_slice(write(None, &rich()).as_bytes());
    bytes.extend_from_slice(b"\xff\xd9");
    let packet = embedded(&bytes).expect("packet");
    assert_eq!(read(packet), rich());
    assert_eq!(embedded(b"no packet here"), None);
    let two = [&bytes[..], write(None, &Meta::default()).as_bytes()].concat();
    assert_eq!(packets(&two).map(|text| read(text) == rich()).collect::<Vec<_>>(), [true, false]);
}
