use std::collections::BTreeSet;

use sin_core::Place;

use super::{
    DC, DIGIKAM, EXIF, LR, MWG_RS, PHOTOSHOP, RDF, SIN, ST_AREA, TIFF, XML, XMP, coordinate,
};
use crate::develop::lightroom::{self, CRS};
use crate::meta::{Area, Face, Flag, Label, Meta, Rating, Rotation, Tag, tidy};
use crate::when::When;
use crate::xml::{Document, Element};

/// A value of one property in one `rdf:Description`.
pub(super) enum Value<'a> {
    Text(String),
    Node(&'a Element),
}

impl Value<'_> {
    pub(super) fn text(&self) -> String {
        match self {
            Self::Text(text) => text.clone(),
            Self::Node(element) => {
                element.attr(RDF, "resource").unwrap_or_else(|| alt_text(element))
            }
        }
    }

    pub(super) fn items(&self) -> Vec<String> {
        match self {
            Self::Text(text) => vec![text.clone()],
            Self::Node(element) => list_items(element),
        }
    }
}

fn list_items(element: &Element) -> Vec<String> {
    container_of(element).map_or_else(
        || vec![element.text()].into_iter().filter(|t| !t.trim().is_empty()).collect(),
        |container| {
            container.elements().filter(|li| li.name.is(RDF, "li")).map(Element::text).collect()
        },
    )
}

/// The bag, sequence or choice an element holds its items in.
pub(super) fn container_of(element: &Element) -> Option<&Element> {
    let is_container = |e: &&Element| ["Bag", "Seq", "Alt"].iter().any(|kind| e.name.is(RDF, kind));
    element.elements().find(is_container)
}

fn alt_text(element: &Element) -> String {
    let Some(container) = container_of(element) else { return element.text() };
    let items: Vec<&Element> = container.elements().filter(|li| li.name.is(RDF, "li")).collect();
    let default = items.iter().find(|li| li.attr(XML, "lang").as_deref() == Some("x-default"));
    default.or_else(|| items.first()).map(|li| li.text()).unwrap_or_default()
}

/// Every property of a description or struct: attributes and child elements.
pub(super) fn fields(element: &Element) -> Vec<(&crate::xml::Name, Value<'_>)> {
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

pub(super) fn descriptions(document: &Document) -> Vec<&Element> {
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
pub(super) struct Found {
    meta: Meta,
    hierarchical: BTreeSet<Tag>,
    flat: Vec<String>,
    rejected: bool,
    latitude: Option<f64>,
    longitude: Option<f64>,
    altitude: Option<f64>,
    below_sea: bool,
    /// The days it was taken on, where Exif's time cannot say them.
    roughly: Option<When>,
    /// Lightroom's edit settings, by name.
    pub(super) lightroom: Vec<(String, String)>,
    /// Whether the packet holds this app's own recipe, which Lightroom's
    /// settings then give way to.
    own_recipe: bool,
}

impl Found {
    pub(super) fn take(&mut self, name: &crate::xml::Name, value: &Value<'_>) {
        let ns = name.ns.as_deref().unwrap_or_default();
        match (ns, name.local.as_str()) {
            (XMP, local) => self.basic(local, value),
            (DC, local) => self.dublin_core(local, value),
            (PHOTOSHOP, "Instructions") => self.meta.note = tidy(Some(&value.text())),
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
    pub(super) fn lightroom(&mut self, ns: &str, local: &str, value: &Value<'_>) {
        let text = || match local {
            "ToneCurvePV2012" => value.items().join(";"),
            _ => value.text(),
        };
        let read = if ns == TIFF { local == "Orientation" } else { lightroom::is_read(local) };
        if read {
            self.lightroom.push((local.to_owned(), text()));
        }
    }

    pub(super) fn rating(&mut self, text: &str) {
        let stars = text.trim().parse::<f64>().unwrap_or_default();
        self.rejected |= stars < 0.0;
        let whole = (0..=Rating::MAX).rev().find(|s| f64::from(*s) <= stars).unwrap_or(0);
        self.meta.rating = Rating::new(whole).unwrap_or_default();
    }

    pub(super) fn nested(&mut self, value: &Value<'_>) {
        self.hierarchical.extend(value.items().iter().filter_map(|t| Tag::parse(t)));
    }

    pub(super) fn ours(&mut self, local: &str, value: &Value<'_>) {
        let text = value.text();
        match local {
            "Favorite" => self.meta.favorite = is_true(&text),
            "Flag" => self.meta.flag = flag_of(&text),
            "Rotation" => {
                let degrees = text.trim().parse().ok().and_then(Rotation::from_degrees);
                self.meta.rotation = degrees.unwrap_or_default();
            }
            "People" => value.items().iter().for_each(|name| self.person(name, None)),
            "Taken" => self.roughly = crate::when::said(&text),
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

    pub(super) fn regions(&mut self, value: &Value<'_>) {
        let Value::Node(regions) = value else { return };
        for region in regions.descendants().into_iter().filter(|e| e.name.is(RDF, "li")) {
            self.meta.people.extend(named_face(region));
        }
    }

    fn gps(&mut self, local: &str, text: &str) {
        match local {
            "GPSLatitude" => self.latitude = coordinate(text),
            "GPSLongitude" => self.longitude = coordinate(text),
            "GPSAltitude" => self.altitude = rational(text),
            "GPSAltitudeRef" => self.below_sea = text.trim() == "1",
            "DateTimeOriginal" => self.meta.taken = crate::when::said(text),
            _ => {}
        }
    }

    pub(super) fn finish(mut self) -> Meta {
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
        let moment = self.meta.taken.filter(|when| when.moment().is_some());
        self.meta.taken = moment.or(self.roughly).or(self.meta.taken);
        let theirs = (!self.own_recipe).then(|| lightroom::recipe(&self.lightroom)).flatten();
        self.meta.develop = theirs.unwrap_or(self.meta.develop);
        self.meta
    }
}

/// The face a region names, if it is of a face and has a name.
pub(super) fn named_face(region: &Element) -> Option<Face> {
    let fields = fields(region);
    let field = |local: &str| fields.iter().find(|(n, _)| n.is(MWG_RS, local)).map(|(_, v)| v);
    let is_face = field("Type").is_none_or(|kind| kind.text().eq_ignore_ascii_case("face"));
    let name = field("Name").filter(|_| is_face)?.text().trim().to_owned();
    (!name.is_empty()).then(|| Face { name, area: field("Area").and_then(area_of) })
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

pub(super) fn is_true(text: &str) -> bool {
    matches!(text.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes")
}

pub(super) fn flag_of(text: &str) -> Flag {
    match text.trim().to_ascii_lowercase().as_str() {
        "pick" | "picked" => Flag::Picked,
        "reject" | "rejected" => Flag::Rejected,
        _ => Flag::Unflagged,
    }
}

pub(super) fn rational(text: &str) -> Option<f64> {
    let (top, bottom) = text.trim().split_once('/').unwrap_or_else(|| (text.trim(), "1"));
    let (top, bottom) = (top.parse::<f64>().ok()?, bottom.parse::<f64>().ok()?);
    (bottom != 0.0).then(|| top / bottom)
}
