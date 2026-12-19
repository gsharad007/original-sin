use std::collections::BTreeSet;

use sin_core::Place;

use super::{
    DC, DIGIKAM, LR, MANAGED, MWG_RS, PREFIXES, RDF, SIN, SKELETON, X, coordinate_text,
    descriptions, fields,
};
use crate::Entry;
use crate::develop::lightroom::CRS;
use crate::meta::{Area, Flag, Meta, Tag};
use crate::xml::{self, Document, Element, Node, escaped};

/// Writes `meta` into `existing` (or a fresh packet), keeping every property it
/// does not manage exactly as it was.
pub fn write(existing: Option<&str>, meta: &Meta) -> String {
    let mut document = existing
        .and_then(xml::parse)
        .filter(|d| d.root().is_some_and(|r| r.name.is(X, "xmpmeta") || r.name.is(RDF, "RDF")))
        .or_else(|| xml::parse(SKELETON))
        .unwrap_or_default();
    let lightroom = has_lightroom(&document);
    if let Some(rdf) = document.root_mut().and_then(|root| root.find_mut(RDF, "RDF")) {
        replace_ours(rdf, meta, lightroom);
    }
    document.render()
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
/// Nothing only this app reads goes in, nor face areas, which a crop would
/// put in the wrong place.
pub fn for_copy(entry: &Entry, place: bool) -> Option<String> {
    let meta = Meta {
        rating: entry.meta.rating,
        label: entry.meta.label,
        tags: entry.meta.tags.clone(),
        caption: entry.caption().map(str::to_owned),
        place: entry.place().filter(|_| place),
        taken: entry.local(),
        creator: entry.meta.creator.clone(),
        copyright: entry.meta.copyright.clone(),
        ..Meta::default()
    };
    (!meta.is_empty()).then(|| write(None, &meta))
}

/// Puts `meta` in place of what this app wrote before. Beside Lightroom's
/// settings, `sin:Recipe` says this app's recipe is now the one, so that
/// a recipe set back to nothing stays so.
fn replace_ours(rdf: &mut Element, meta: &Meta, lightroom: bool) {
    for node in &mut rdf.children {
        if let Node::Element(description) = node {
            strip_managed(description);
        }
    }
    drop_empty_descriptions(rdf);
    while matches!(rdf.children.last(), Some(Node::Text(t)) if t.trim().is_empty()) {
        rdf.children.pop();
    }
    if !meta.is_empty() || lightroom {
        rdf.children.push(Node::Element(description_of(meta, lightroom)));
    }
    rdf.children.push(Node::Text("\n ".to_owned()));
}

fn is_managed(name: &crate::xml::Name) -> bool {
    MANAGED.iter().any(|(ns, local)| name.is(ns, local))
        || crate::develop::NAMES.iter().any(|local| name.is(SIN, local))
}

fn strip_managed(element: &mut Element) {
    if !element.name.is(RDF, "Description") {
        return;
    }
    element.attrs.retain(|attr| !is_managed(&attr.name));
    element.children.retain(|node| !matches!(node, Node::Element(e) if is_managed(&e.name)));
}

fn drop_empty_descriptions(element: &mut Element) {
    element.children.retain(|node| match node {
        Node::Element(e) if e.name.is(RDF, "Description") => !is_bare(e),
        _ => true,
    });
}

fn is_bare(description: &Element) -> bool {
    let only_about = description
        .attrs
        .iter()
        .all(|a| a.is_declaration() || a.name.is(RDF, "about") || a.name.raw == "rdf:about");
    only_about && description.elements().next().is_none()
}

fn description_of(meta: &Meta, own_recipe: bool) -> Element {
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
    for child in complex_properties(meta) {
        description = description.with(Node::Text("\n   ".to_owned())).with(Node::Element(child));
    }
    description.with(Node::Text("\n  ".to_owned()))
}

fn simple_properties(meta: &Meta) -> Vec<(String, String)> {
    let rating = (meta.rating.stars() > 0).then(|| meta.rating.stars().to_string());
    let flag = match meta.flag {
        Flag::Unflagged => None,
        Flag::Picked => Some("pick".to_owned()),
        Flag::Rejected => Some("reject".to_owned()),
    };
    let rotation = (meta.rotation.turns() > 0).then(|| meta.rotation.degrees().to_string());
    let mut found = vec![
        ("xmp:Rating", rating),
        ("xmp:Label", meta.label.map(|l| l.name().to_owned())),
        ("sin:Favorite", meta.favorite.then(|| "True".to_owned())),
        ("sin:Flag", flag),
        ("sin:Rotation", rotation),
        ("exif:DateTimeOriginal", meta.taken.map(crate::when::xmp_text)),
        ("xmpRights:Marked", meta.copyright.as_ref().map(|_| "True".to_owned())),
    ];
    found.extend(meta.place.map(gps_properties).unwrap_or_default());
    let develop = crate::develop::properties(&meta.develop);
    found.extend(develop.into_iter().map(|(name, value)| (name, Some(value))));
    found.into_iter().filter_map(|(name, value)| Some((name.to_owned(), value?))).collect()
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

fn complex_properties(meta: &Meta) -> Vec<Element> {
    let mut found = tag_properties(meta);
    found.extend(meta.caption.as_deref().map(|text| alternative("dc:description", text)));
    found.extend(meta.creator.as_deref().map(creators));
    found.extend(meta.copyright.as_deref().map(|text| alternative("dc:rights", text)));
    found.extend(regions(meta));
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

/// The makers in order, one to an item; several are typed apart with `;`.
fn creators(text: &str) -> Element {
    let names = text.split(';').map(str::trim).filter(|name| !name.is_empty());
    list("dc:creator", DC, "rdf:Seq", names.map(str::to_owned))
}

pub(super) fn regions(meta: &Meta) -> Option<Element> {
    let placed: Vec<(&str, Area)> =
        meta.people.iter().filter_map(|f| Some((f.name.as_str(), f.area?))).collect();
    if placed.is_empty() {
        return None;
    }
    let bag = placed.into_iter().fold(Element::new("rdf:Bag", RDF, vec![]), |bag, (name, area)| {
        bag.with(Node::Element(region(name, area)))
    });
    let resource = || vec![("rdf:parseType".to_owned(), "Resource".to_owned())];
    let list = Element::new("mwg-rs:RegionList", MWG_RS, vec![]).with(Node::Element(bag));
    Some(Element::new("mwg-rs:Regions", MWG_RS, resource()).with(Node::Element(list)))
}

pub(super) fn region(name: &str, area: Area) -> Element {
    let [x, y, w, h] = area.fractions();
    let attrs = [("x", x), ("y", y), ("w", w), ("h", h)]
        .map(|(key, value)| (format!("stArea:{key}"), format!("{value:.4}")))
        .into_iter()
        .chain([("stArea:unit".to_owned(), "normalized".to_owned())])
        .collect();
    let field = |raw: &str, text: &str| {
        Node::Element(Element::new(raw, MWG_RS, vec![]).with(Node::Text(escaped(text))))
    };
    Element::new("rdf:li", RDF, vec![("rdf:parseType".to_owned(), "Resource".to_owned())])
        .with(field("mwg-rs:Name", name))
        .with(field("mwg-rs:Type", "Face"))
        .with(Node::Element(Element::new("mwg-rs:Area", MWG_RS, attrs)))
}
