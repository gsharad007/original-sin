//! XMP sidecars: read what other tools wrote, write ours without losing theirs.

use std::collections::BTreeSet;

use sin_core::Place;

use crate::Entry;
use crate::develop::lightroom::{self, CRS};
use crate::meta::{Area, Face, Flag, Label, Meta, Rating, Rotation, Tag, tidy};
use crate::xml::{self, Document, Element, Node, escaped};

mod said;

pub use said::said;

pub(crate) const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const X: &str = "adobe:ns:meta/";
const XMP: &str = "http://ns.adobe.com/xap/1.0/";
const XMP_RIGHTS: &str = "http://ns.adobe.com/xap/1.0/rights/";
const DC: &str = "http://purl.org/dc/elements/1.1/";
const LR: &str = "http://ns.adobe.com/lightroom/1.0/";
const DIGIKAM: &str = "http://www.digikam.org/ns/1.0/";
const EXIF: &str = "http://ns.adobe.com/exif/1.0/";
const MWG_RS: &str = "http://www.metadataworkinggroup.com/schemas/regions/";
const ST_AREA: &str = "http://ns.adobe.com/xmp/sType/Area#";
const SIN: &str = "https://github.com/gsharad007/original-sin/ns/1.0/";
const XML: &str = "http://www.w3.org/XML/1998/namespace";
const TIFF: &str = "http://ns.adobe.com/tiff/1.0/";

const MANAGED: [(&str, &str); 21] = [
    (XMP, "Rating"),
    (XMP, "Label"),
    (XMP_RIGHTS, "Marked"),
    (DC, "subject"),
    (DC, "description"),
    (DC, "creator"),
    (DC, "rights"),
    (LR, "hierarchicalSubject"),
    (DIGIKAM, "TagsList"),
    (EXIF, "GPSLatitude"),
    (EXIF, "GPSLongitude"),
    (EXIF, "GPSAltitude"),
    (EXIF, "GPSAltitudeRef"),
    (EXIF, "GPSVersionID"),
    (EXIF, "DateTimeOriginal"),
    (MWG_RS, "Regions"),
    (SIN, "Favorite"),
    (SIN, "Flag"),
    (SIN, "Rotation"),
    (SIN, "People"),
    (SIN, "Recipe"),
];

const PREFIXES: [(&str, &str); 10] = [
    ("xmp", XMP),
    ("xmpRights", XMP_RIGHTS),
    ("dc", DC),
    ("lr", LR),
    ("digiKam", DIGIKAM),
    ("exif", EXIF),
    ("mwg-rs", MWG_RS),
    ("stArea", ST_AREA),
    ("sin", SIN),
    ("rdf", RDF),
];

const SKELETON: &str = "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n<x:xmpmeta xmlns:x=\"adobe:ns:meta/\" x:xmptk=\"Original Sin\">\n <rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\">\n </rdf:RDF>\n</x:xmpmeta>\n<?xpacket end=\"w\"?>\n";

/// A value of one property in one `rdf:Description`.
enum Value<'a> {
    Text(String),
    Node(&'a Element),
}

impl Value<'_> {
    fn text(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::Node(element) => {
                element.attr(RDF, "resource").unwrap_or_else(|| alt_text(element))
            }
        }
    }

    fn items(&self) -> Vec<String> {
        match self {
            Self::Text(text) => vec![text.clone()],
            Self::Node(element) => list_items(element),
        }
    }
}

fn list_items(element: &Element) -> Vec<String> {
    let container = element.elements().find(|e| is_container(e));
    container.map_or_else(
        || vec![element.text()].into_iter().filter(|t| !t.trim().is_empty()).collect(),
        |container| {
            container.elements().filter(|li| li.name.is(RDF, "li")).map(Element::text).collect()
        },
    )
}

fn is_container(element: &Element) -> bool {
    ["Bag", "Seq", "Alt"].iter().any(|kind| element.name.is(RDF, kind))
}

fn alt_text(element: &Element) -> String {
    let Some(container) = element.elements().find(|e| is_container(e)) else {
        return element.text();
    };
    let items: Vec<&Element> = container.elements().filter(|li| li.name.is(RDF, "li")).collect();
    let default = items.iter().find(|li| li.attr(XML, "lang").as_deref() == Some("x-default"));
    default.or_else(|| items.first()).map(|li| li.text()).unwrap_or_default()
}

/// Every property of a description or struct: attributes and child elements.
fn fields(element: &Element) -> Vec<(&crate::xml::Name, Value<'_>)> {
    let nested = element.elements().find(|e| e.name.is(RDF, "Description"));
    let own = element
        .attrs
        .iter()
        .filter(|a| !a.is_declaration() && a.name.ns.as_deref() != Some(RDF))
        .map(|a| (&a.name, Value::Text(a.value())));
    let children = element.elements().filter(|e| !e.name.is(RDF, "Description"));
    let mut found: Vec<_> = own.chain(children.map(|e| (&e.name, Value::Node(e)))).collect();
    found.extend(nested.map(fields).unwrap_or_default());
    found
}

fn descriptions(document: &Document) -> Vec<&Element> {
    let Some(root) = document.root() else { return Vec::new() };
    let rdf = if root.name.is(RDF, "RDF") {
        Some(root)
    } else {
        root.descendants().into_iter().find(|e| e.name.is(RDF, "RDF"))
    };
    rdf.map(|rdf| rdf.elements().filter(|e| e.name.is(RDF, "Description")).collect())
        .unwrap_or_default()
}

#[derive(Default)]
struct Found {
    meta: Meta,
    hierarchical: BTreeSet<Tag>,
    flat: Vec<String>,
    rejected: bool,
    latitude: Option<f64>,
    longitude: Option<f64>,
    altitude: Option<f64>,
    below_sea: bool,
    /// Lightroom's edit settings, by name.
    lightroom: Vec<(String, String)>,
    /// Whether the packet holds this app's own recipe, which Lightroom's
    /// settings then give way to.
    own_recipe: bool,
}

impl Found {
    fn take(&mut self, name: &crate::xml::Name, value: &Value<'_>) {
        let ns = name.ns.as_deref().unwrap_or_default();
        match (ns, name.local.as_str()) {
            (XMP, local) => self.basic(local, value),
            (DC, local) => self.dublin_core(local, value),
            (LR, "hierarchicalSubject") | (DIGIKAM, "TagsList") => self.nested(value),
            (MWG_RS, "Regions") => self.regions(value),
            (SIN, _) => self.ours(&name.local, value),
            (EXIF, _) => self.gps(&name.local, &value.text()),
            (CRS | TIFF, local) => self.lightroom(ns, local, value),
            _ => {}
        }
    }

    /// The rating and colour label of XMP's basic schema.
    fn basic(&mut self, local: &str, value: &Value<'_>) {
        match local {
            "Rating" => self.rating(&value.text()),
            "Label" => self.meta.label = Label::parse(&value.text()),
            _ => {}
        }
    }

    /// The caption, creator, copyright and keywords of Dublin Core.
    fn dublin_core(&mut self, local: &str, value: &Value<'_>) {
        match local {
            "description" => self.meta.caption = tidy(Some(&value.text())),
            "creator" => self.meta.creator = tidy(Some(&value.items().join("; "))),
            "rights" => self.meta.copyright = tidy(Some(&value.text())),
            "subject" => self.flat.extend(value.items()),
            _ => {}
        }
    }

    /// Lightroom's settings, and the turn it wrote beside them.
    fn lightroom(&mut self, ns: &str, local: &str, value: &Value<'_>) {
        let text = || match local {
            "ToneCurvePV2012" => value.items().join(";"),
            _ => value.text(),
        };
        let read = if ns == TIFF { local == "Orientation" } else { lightroom::is_read(local) };
        if read {
            self.lightroom.push((local.to_owned(), text()));
        }
    }

    fn rating(&mut self, text: &str) {
        let stars = text.trim().parse::<f64>().unwrap_or_default();
        self.rejected |= stars < 0.0;
        let whole = (0..=Rating::MAX).rev().find(|s| f64::from(*s) <= stars).unwrap_or(0);
        self.meta.rating = Rating::new(whole).unwrap_or_default();
    }

    fn nested(&mut self, value: &Value<'_>) {
        self.hierarchical.extend(value.items().iter().filter_map(|t| Tag::parse(t)));
    }

    fn ours(&mut self, local: &str, value: &Value<'_>) {
        let text = value.text();
        match local {
            "Favorite" => self.meta.favorite = is_true(&text),
            "Flag" => self.meta.flag = flag_of(&text),
            "Rotation" => {
                let degrees = text.trim().parse().ok().and_then(Rotation::from_degrees);
                self.meta.rotation = degrees.unwrap_or_default();
            }
            "People" => value.items().iter().for_each(|name| self.person(name, None)),
            "Recipe" => self.own_recipe = true,
            _ => self.own_recipe |= crate::develop::take(&mut self.meta.develop, local, &text),
        }
    }

    fn person(&mut self, name: &str, area: Option<Area>) {
        let name = name.trim();
        if !name.is_empty() {
            self.meta.people.push(Face { name: name.to_owned(), area });
        }
    }

    fn regions(&mut self, value: &Value<'_>) {
        let Value::Node(regions) = value else { return };
        for region in regions.descendants().into_iter().filter(|e| e.name.is(RDF, "li")) {
            self.region(region);
        }
    }

    fn region(&mut self, region: &Element) {
        let fields = fields(region);
        let text_of =
            |local: &str| fields.iter().find(|(n, _)| n.is(MWG_RS, local)).map(|(_, v)| v.text());
        let is_face = text_of("Type").is_none_or(|kind| kind.eq_ignore_ascii_case("face"));
        let area = fields.iter().find(|(n, _)| n.is(MWG_RS, "Area")).and_then(|(_, v)| area_of(v));
        if let Some(name) = text_of("Name").filter(|_| is_face) {
            self.person(&name, area);
        }
    }

    fn gps(&mut self, local: &str, text: &str) {
        match local {
            "GPSLatitude" => self.latitude = coordinate(text),
            "GPSLongitude" => self.longitude = coordinate(text),
            "GPSAltitude" => self.altitude = rational(text),
            "GPSAltitudeRef" => self.below_sea = text.trim() == "1",
            "DateTimeOriginal" => self.meta.taken = crate::when::parse(text),
            _ => {}
        }
    }

    fn finish(mut self) -> Meta {
        let segments: BTreeSet<String> = self
            .hierarchical
            .iter()
            .flat_map(|tag| tag.segments().map(str::to_lowercase).collect::<Vec<_>>())
            .collect();
        let flat = self.flat.iter().filter(|k| !segments.contains(&k.trim().to_lowercase()));
        self.meta.tags = flat.filter_map(|k| Tag::parse(k)).chain(self.hierarchical).collect();
        if self.rejected && self.meta.flag == Flag::Unflagged {
            self.meta.flag = Flag::Rejected;
        }
        let altitude = self.altitude.map(|a| if self.below_sea { -a } else { a });
        self.meta.place = self
            .latitude
            .zip(self.longitude)
            .and_then(|(lat, lon)| Place::try_new(lat, lon, altitude));
        let theirs = (!self.own_recipe).then(|| lightroom::recipe(&self.lightroom)).flatten();
        self.meta.develop = theirs.unwrap_or(self.meta.develop);
        self.meta
    }
}

fn area_of(value: &Value<'_>) -> Option<Area> {
    let Value::Node(element) = value else { return None };
    let fields = fields(element);
    let number = |local: &str| {
        fields
            .iter()
            .find(|(n, _)| n.is(ST_AREA, local))
            .and_then(|(_, v)| v.text().trim().parse().ok())
    };
    Area::from_fractions(number("x")?, number("y")?, number("w")?, number("h")?)
}

fn is_true(text: &str) -> bool {
    matches!(text.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes")
}

fn flag_of(text: &str) -> Flag {
    match text.trim().to_ascii_lowercase().as_str() {
        "pick" | "picked" => Flag::Picked,
        "reject" | "rejected" => Flag::Rejected,
        _ => Flag::Unflagged,
    }
}

fn rational(text: &str) -> Option<f64> {
    let (top, bottom) = text.trim().split_once('/').unwrap_or_else(|| (text.trim(), "1"));
    let (top, bottom) = (top.parse::<f64>().ok()?, bottom.parse::<f64>().ok()?);
    (bottom != 0.0).then(|| top / bottom)
}

/// `DDD,MM.mmK`, `DDD,MM,SSK` or a plain signed decimal.
pub(crate) fn coordinate(text: &str) -> Option<f64> {
    let text = text.trim();
    let last = text.chars().last()?;
    let sign = match last.to_ascii_uppercase() {
        'S' | 'W' => -1.0,
        'N' | 'E' => 1.0,
        _ => return text.parse().ok(),
    };
    let body = text.strip_suffix(last)?;
    let parts: Vec<f64> = body.split(',').map(|p| p.trim().parse().ok()).collect::<Option<_>>()?;
    let value =
        parts.iter().zip([1.0, 60.0, 3600.0]).map(|(part, scale)| part / scale).sum::<f64>();
    (!parts.is_empty() && parts.len() <= 3).then_some(sign * value)
}

pub(crate) fn coordinate_text(value: f64, positive: char, negative: char) -> String {
    let hemisphere = if value < 0.0 { negative } else { positive };
    let magnitude = value.abs();
    let degrees = magnitude.trunc();
    format!("{degrees:.0},{:.6}{hemisphere}", (magnitude - degrees) * 60.0)
}

/// Reads the metadata from an XMP packet or sidecar. Unknown content is ignored.
#[must_use]
pub fn read(text: &str) -> Meta {
    let Some(document) = xml::parse(text) else { return Meta::default() };
    let mut found = Found::default();
    for description in descriptions(&document) {
        for (name, value) in fields(description) {
            found.take(name, &value);
        }
    }
    found.finish()
}

/// The first XMP packet embedded in a photo, if any: a JPEG's, PNG's,
/// TIFF's, raw file's, HEIC's or WebP's.
#[must_use]
pub fn embedded(bytes: &[u8]) -> Option<&str> {
    const END: &[u8] = b"</x:xmpmeta>";
    let start = memchr::memmem::find(bytes, b"<x:xmpmeta")?;
    let end = start + memchr::memmem::find(bytes.get(start..)?, END)? + END.len();
    std::str::from_utf8(bytes.get(start..end)?).ok()
}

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

fn regions(meta: &Meta) -> Option<Element> {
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

fn region(name: &str, area: Area) -> Element {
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

#[cfg(test)]
mod tests {
    use super::*;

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
            taken: crate::when::parse("2023-07-14 21:30:05"),
            develop: developed(),
            creator: Some("Ann Lee; Bo".into()),
            copyright: Some("\u{a9} 2023 Ann Lee".into()),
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
        assert_eq!(
            (copy.caption, copy.tags, copy.taken),
            (rich().caption, rich().tags, rich().taken)
        );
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
    }
}
