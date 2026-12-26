use std::collections::BTreeSet;

use sin_core::Place;

use super::regions::{Foreign, regions};
use super::{
    DC, DIGIKAM, LR, MANAGED, PHOTOSHOP, PREFIXES, RDF, SIN, SKELETON, X, coordinate_text,
    descriptions, fields,
};
use crate::Entry;
use crate::develop::lightroom::CRS;
use crate::meta::{Flag, Meta, Tag};
use crate::when::When;
use crate::xml::{self, Document, Element, Name, Node, escaped};

/// Writes `meta` into `existing` (or a fresh packet), keeping every property it
/// does not manage exactly as it was. Ask [`is_packet`] first: what is none
/// has nothing that could be kept.
#[must_use]
pub fn write(existing: Option<&str>, meta: &Meta) -> String {
    let mut document = opened(existing);
    let lightroom = has_lightroom(&document);
    if let Some(rdf) = document.root_mut().and_then(|root| root.find_mut(RDF, "RDF")) {
        replace_ours(rdf, meta, lightroom);
    }
    document.render()
}

/// Whether `text` is a whole packet, which can be written into with all else
/// it holds kept.
#[must_use]
pub fn is_packet(text: &str) -> bool {
    packet(text).is_some()
}

fn packet(text: &str) -> Option<Document> {
    let mut document = xml::parse(text)?;
    let root = document.root_mut()?;
    let is_known = root.name.is(X, "xmpmeta") || root.name.is(RDF, "RDF");
    (is_known && root.find_mut(RDF, "RDF").is_some()).then_some(document)
}

/// The packet `existing`, or a fresh one if it is none.
fn opened(existing: Option<&str>) -> Document {
    existing.and_then(packet).or_else(|| xml::parse(SKELETON)).unwrap_or_default()
}

/// The packet `existing`, or a fresh one, with `description` in place of
/// the properties `replaces` names, and all else as it was.
pub(super) fn beside(
    existing: Option<&str>,
    replaces: impl Fn(&Name) -> bool,
    description: Element,
) -> String {
    let mut document = opened(existing);
    if let Some(rdf) = document.root_mut().and_then(|root| root.find_mut(RDF, "RDF")) {
        strip_all(rdf, &replaces);
        rdf.children.push(Node::Element(description));
        rdf.children.push(Node::Text("\n ".to_owned()));
    }
    document.render()
}

/// The packet without the properties `gone` names and with all else as it
/// was, or none if that leaves nothing.
pub(super) fn without(packet: &str, gone: impl Fn(&Name) -> bool) -> Option<String> {
    let (mut fresh, mut document) = (opened(None), xml::parse(packet)?);
    let root = document.root_mut()?;
    strip_all(root.find_mut(RDF, "RDF")?, &gone);
    let left = root.find_mut(RDF, "Description").is_some();
    // WHY: a packet found in a file comes without the wrapper it was written in
    std::mem::swap(fresh.root_mut()?, root);
    left.then(|| fresh.render())
}

/// Whether a packet holds Lightroom's edit settings.
fn has_lightroom(document: &Document) -> bool {
    descriptions(document)
        .into_iter()
        .any(|d| fields(d).iter().any(|(name, _)| name.ns.as_deref() == Some(CRS)))
}

/// The packet a copy of a photo carries, or none if there is nothing to
/// say.
///
/// It holds who made it, the copyright, the caption, the tags, the stars,
/// the colour label and when it was taken, and where if `place` says so.
/// Face areas stay out, as a crop would put them in the wrong place, and so
/// do the edits, which the copy shows already: [`super::telling`] says how
/// it was made.
pub fn for_copy(entry: &Entry, place: bool) -> Option<String> {
    let meta = Meta {
        rating: entry.meta.rating,
        label: entry.meta.label,
        tags: entry.meta.tags.clone(),
        caption: entry.caption().map(str::to_owned),
        place: entry.place().filter(|_| place),
        taken: entry.when(),
        creator: entry.meta.creator.clone(),
        copyright: entry.meta.copyright.clone(),
        ..Meta::default()
    };
    (!meta.is_empty()).then(|| write(None, &meta))
}

/// Puts `meta` in place of what this app wrote before, keeping the regions
/// of other tools beside the named faces. Beside Lightroom's
/// settings, `sin:Recipe` says this app's recipe is now the one, so that
/// a recipe set back to nothing stays so.
fn replace_ours(rdf: &mut Element, meta: &Meta, lightroom: bool) {
    let mut foreign = Foreign::default();
    for description in descriptions_in(rdf) {
        foreign.take(description);
        strip(description, &is_managed);
    }
    tidied(rdf);
    if !meta.is_empty() || lightroom || !foreign.is_empty() {
        rdf.children.push(Node::Element(description_of(meta, lightroom, &foreign)));
    }
    rdf.children.push(Node::Text("\n ".to_owned()));
}

fn is_managed(name: &Name) -> bool {
    MANAGED.iter().any(|(ns, local)| name.is(ns, local))
        || crate::develop::NAMES.iter().any(|local| name.is(SIN, local))
}

/// Each description in the packet.
fn descriptions_in(rdf: &mut Element) -> impl Iterator<Item = &mut Element> {
    rdf.children.iter_mut().filter_map(|node| match node {
        Node::Element(element) if element.name.is(RDF, "Description") => Some(element),
        _ => None,
    })
}

/// Takes the properties `gone` names off every description, and drops
/// those that then say nothing.
fn strip_all(rdf: &mut Element, gone: &impl Fn(&Name) -> bool) {
    descriptions_in(rdf).for_each(|description| strip(description, gone));
    tidied(rdf);
}

/// Takes the properties `gone` names off a description.
fn strip(description: &mut Element, gone: &impl Fn(&Name) -> bool) {
    description.attrs.retain(|attr| !gone(&attr.name));
    description.children.retain(|node| !matches!(node, Node::Element(e) if gone(&e.name)));
}

/// Drops descriptions that say nothing any more, and the space at the end.
fn tidied(rdf: &mut Element) {
    rdf.children.retain(|node| match node {
        Node::Element(e) if e.name.is(RDF, "Description") => !is_bare(e),
        _ => true,
    });
    while matches!(rdf.children.last(), Some(Node::Text(t)) if t.trim().is_empty()) {
        rdf.children.pop();
    }
}

fn is_bare(description: &Element) -> bool {
    let only_about = description
        .attrs
        .iter()
        .all(|a| a.is_declaration() || a.name.is(RDF, "about") || a.name.raw == "rdf:about");
    only_about && description.elements().next().is_none()
}

fn description_of(meta: &Meta, own_recipe: bool, foreign: &Foreign) -> Element {
    let mut attrs: Vec<(String, String)> = PREFIXES
        .iter()
        .filter(|(prefix, _)| *prefix != "rdf")
        .map(|(prefix, uri)| (format!("xmlns:{prefix}"), (*uri).to_owned()))
        .collect();
    attrs.insert(0, ("rdf:about".to_owned(), String::new()));
    attrs.extend(simple_properties(meta));
    if own_recipe {
        attrs.push(("sin:Recipe".to_owned(), "own".to_owned()));
    }
    let mut description = Element::new("rdf:Description", RDF, attrs);
    for child in complex_properties(meta, foreign) {
        description = description.with(Node::Text("\n   ".to_owned())).with(Node::Element(child));
    }
    description.with(Node::Text("\n  ".to_owned()))
}

fn simple_properties(meta: &Meta) -> Vec<(String, String)> {
    let rating = (meta.rating.stars() > 0).then(|| meta.rating.stars().to_string());
    let rotation = (meta.rotation.turns() > 0).then(|| meta.rotation.degrees().to_string());
    let mut found = vec![
        ("xmp:Rating", rating),
        ("xmp:Label", meta.label.map(|l| l.name().to_owned())),
        ("sin:Favorite", meta.favorite.then(|| "True".to_owned())),
        ("sin:Flag", flag_word(meta.flag).map(str::to_owned)),
        ("sin:Rotation", rotation),
        ("exif:DateTimeOriginal", meta.taken.and_then(When::xmp_text)),
        ("sin:Taken", meta.taken.and_then(When::xmp_days)),
        ("xmpRights:Marked", meta.copyright.as_ref().map(|_| "True".to_owned())),
    ];
    found.extend(meta.place.map(gps_properties).unwrap_or_default());
    let develop = crate::develop::properties(&meta.develop);
    found.extend(develop.into_iter().map(|(name, value)| (name, Some(value))));
    found.into_iter().filter_map(|(name, value)| Some((name.to_owned(), value?))).collect()
}

const fn flag_word(flag: Flag) -> Option<&'static str> {
    match flag {
        Flag::Unflagged => None,
        Flag::Picked => Some("pick"),
        Flag::Rejected => Some("reject"),
    }
}

fn gps_properties(place: Place) -> Vec<(&'static str, Option<String>)> {
    vec![
        ("exif:GPSVersionID", Some("2.2.0.0".to_owned())),
        ("exif:GPSLatitude", Some(coordinate_text(place.latitude(), 'N', 'S'))),
        ("exif:GPSLongitude", Some(coordinate_text(place.longitude(), 'E', 'W'))),
        ("exif:GPSAltitude", place.altitude().map(|a| format!("{:.0}/100", a.abs() * 100.0))),
        (
            "exif:GPSAltitudeRef",
            place.altitude().map(|a| if a < 0.0 { "1" } else { "0" }.to_owned()),
        ),
    ]
}

fn tag_properties(meta: &Meta) -> Vec<Element> {
    if meta.tags.is_empty() {
        return Vec::new();
    }
    let leaves: BTreeSet<&str> = meta.tags.iter().map(Tag::leaf).collect();
    let nested = meta.tags.iter().map(|t| t.joined('|'));
    let digikam = meta.tags.iter().map(Tag::to_string);
    vec![
        list("dc:subject", DC, "rdf:Bag", leaves.into_iter().map(str::to_owned)),
        list("lr:hierarchicalSubject", LR, "rdf:Bag", nested),
        list("digiKam:TagsList", DIGIKAM, "rdf:Seq", digikam),
    ]
}

fn complex_properties(meta: &Meta, foreign: &Foreign) -> Vec<Element> {
    let mut found = tag_properties(meta);
    found.extend(meta.caption.as_deref().map(|text| alternative("dc:description", text)));
    found.extend(meta.creator.as_deref().map(creators));
    found.extend(meta.copyright.as_deref().map(|text| alternative("dc:rights", text)));
    found.extend(meta.note.as_deref().map(note));
    found.extend(regions(meta, foreign));
    let unplaced = meta.people.iter().filter(|f| f.area.is_none()).map(|f| f.name.clone());
    let unplaced: Vec<String> = unplaced.collect();
    if !unplaced.is_empty() {
        found.push(list("sin:People", SIN, "rdf:Bag", unplaced.into_iter()));
    }
    found
}

fn list(raw: &str, ns: &str, kind: &str, items: impl Iterator<Item = String>) -> Element {
    let container = items.fold(Element::new(kind, RDF, vec![]), |bag, item| {
        bag.with(Node::Element(
            Element::new("rdf:li", RDF, vec![]).with(Node::Text(escaped(&item))),
        ))
    });
    Element::new(raw, ns, vec![]).with(Node::Element(container))
}

/// A text in the default language, as captions and copyright notices are
/// kept.
fn alternative(raw: &str, text: &str) -> Element {
    let item = Element::new("rdf:li", RDF, vec![("xml:lang".to_owned(), "x-default".to_owned())])
        .with(Node::Text(escaped(text)));
    let alt = Element::new("rdf:Alt", RDF, vec![]).with(Node::Element(item));
    Element::new(raw, DC, vec![]).with(Node::Element(alt))
}

/// A note, which may be of several lines and so is no attribute.
fn note(text: &str) -> Element {
    let note = Element::new("photoshop:Instructions", PHOTOSHOP, vec![]);
    note.with(Node::Text(escaped(text)))
}

/// The makers in order, one to an item; several are typed apart with `;`.
fn creators(text: &str) -> Element {
    let names = text.split(';').map(str::trim).filter(|name| !name.is_empty());
    list("dc:creator", DC, "rdf:Seq", names.map(str::to_owned))
}
