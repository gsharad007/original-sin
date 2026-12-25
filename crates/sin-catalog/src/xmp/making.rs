//! How a file was made, as XMP keeps it: one `sin:MadeFrom` property that
//! holds what it is, the settings, and each original with its edits.
//!
//! The edits go under the names a sidecar gives them, but inside this
//! property, so that they are never taken for edits still to be made.

use std::borrow::Cow;

use sin_core::ContentHash;

use super::found::{Value, container_of};
use super::{RDF, SIN, descriptions, fields, packets, write};
use crate::develop::{self, Develop};
use crate::making::{Making, Original, Settings};
use crate::meta::Rotation;
use crate::xml::{self, Element, Name, Node};

/// The property that says how a file was made.
const MADE_FROM: &str = "MadeFrom";
const XMP_NOTE: &str = "http://ns.adobe.com/xmp/note/";

/// The packet, or a new one, saying too how the file was made, in place of
/// what it said of that before.
#[must_use]
pub fn telling(existing: Option<&str>, making: &Making) -> String {
    let own = Element::new("rdf:Description", RDF, about("xmlns:sin", SIN));
    let own = own.with(Node::Element(made_from(making)));
    write::beside(existing, |name| name.is(SIN, MADE_FROM), own)
}

/// The packet, or a new one, saying that the file holds more of it: the
/// rest, whose MD5 hash in hex digits is `rest`.
#[must_use]
pub fn continued(existing: Option<&str>, rest: &str) -> String {
    let mut attrs = about("xmlns:xmpNote", XMP_NOTE);
    attrs.push(("xmpNote:HasExtendedXMP".to_owned(), rest.to_owned()));
    let is_note = |name: &Name| name.is(XMP_NOTE, "HasExtendedXMP");
    write::beside(existing, is_note, Element::new("rdf:Description", RDF, attrs))
}

fn about(prefix: &str, uri: &str) -> Vec<(String, String)> {
    vec![("rdf:about".to_owned(), String::new()), (prefix.to_owned(), uri.to_owned())]
}

fn made_from(making: &Making) -> Element {
    let said =
        [("What", &making.what), ("App", &making.app)].map(|(name, value)| named(name, value));
    let settings = Element::new("sin:Settings", SIN, properties(&making.settings));
    let each = making.originals.iter().map(|one| Element::new("rdf:li", RDF, original(one)));
    let originals = each.fold(Element::new("rdf:Seq", RDF, vec![]), |all, one| {
        all.with(Node::Text("\n     ".to_owned())).with(Node::Element(one))
    });
    let originals = Element::new("sin:Originals", SIN, vec![]).with(Node::Element(originals));
    let all = Element::new("rdf:Description", RDF, said.into())
        .with(Node::Element(settings))
        .with(Node::Element(originals));
    Element::new("sin:MadeFrom", SIN, vec![]).with(Node::Element(all))
}

fn original(one: &Original) -> Vec<(String, String)> {
    let turned = (one.rotation != Rotation::default())
        .then(|| named("Rotation", &one.rotation.degrees().to_string()));
    let edits = develop::properties(&one.develop).into_iter();
    let edits = edits.map(|(name, value)| (name.to_owned(), value));
    let is = [named("File", &one.name), named("Content", &one.content.to_string())];
    is.into_iter().chain(turned).chain(edits).chain(properties(&one.settings)).collect()
}

fn properties(settings: &Settings) -> Vec<(String, String)> {
    settings.iter().map(|(name, value)| named(name, value)).collect()
}

/// A property of this app's. A character XML cannot hold becomes a space.
fn named(name: &str, value: &str) -> (String, String) {
    (format!("sin:{name}"), value.replace(char::is_control, " "))
}

/// How the packet says the file was made, if it does.
#[must_use]
pub fn making(text: &str) -> Option<Making> {
    let document = xml::parse(text)?;
    let own = descriptions(&document).into_iter().flat_map(fields);
    own.filter(|(name, _)| name.is(SIN, MADE_FROM)).find_map(|(_, value)| read(&value))
}

/// How a photo says it was made, if it does.
#[must_use]
pub fn making_in(bytes: &[u8]) -> Option<Making> {
    making(&told_in(bytes)?)
}

/// The packet in which a photo says how it was made, if it does: one of
/// its own, or the rest of one too long for a single part of a JPEG.
#[must_use]
pub fn told_in(bytes: &[u8]) -> Option<Cow<'_, str>> {
    let tells = |text: &str| making(text).is_some();
    let whole = || super::extended::rest(bytes).filter(|text| tells(text));
    let own = packets(bytes).find(|text| tells(text));
    own.map(Cow::Borrowed).or_else(|| whole().map(Cow::Owned))
}

/// What a packet says besides how the file was made, as it was before
/// [`telling`], or none if it says nothing else.
#[must_use]
pub fn untold(packet: &str) -> Option<String> {
    write::without(packet, |name| name.is(SIN, MADE_FROM))
}

fn read(value: &Value<'_>) -> Option<Making> {
    let Value::Node(element) = value else { return None };
    let mut found = Making::default();
    for (name, value) in fields(element) {
        match (name.local.as_str(), &value) {
            ("What", _) => found.what = value.text(),
            ("App", _) => found.app = value.text(),
            ("Settings", Value::Node(settings)) => found.settings = set(settings),
            ("Originals", Value::Node(all)) => (found.originals, found.damaged) = originals(all),
            _ => {}
        }
    }
    Some(found)
}

fn set(element: &Element) -> Settings {
    fields(element).iter().map(|(name, value)| (name.local.clone(), value.text())).collect()
}

/// The originals, and whether any of what was said of them is lost.
fn originals(all: &Element) -> (Vec<Original>, bool) {
    let items = container_of(all).into_iter().flat_map(Element::elements);
    let said: Vec<Settings> = items.map(set).collect();
    let read: Vec<_> = said.iter().cloned().map(read_original).collect();
    let mut both = said.into_iter().zip(&read);
    let is_damaged = both.any(|(said, one)| !one.as_ref().is_some_and(|one| says(one, said)));
    (read.into_iter().flatten().collect(), is_damaged)
}

/// Whether the original, written again, says just this.
fn says(one: &Original, mut said: Settings) -> bool {
    let local = |(name, value): (String, String)| (name.replacen("sin:", "", 1), value);
    let mut again: Settings = original(one).into_iter().map(local).collect();
    said.sort();
    again.sort();
    said == again
}

/// The original these properties tell of, if they give its hash.
fn read_original(said: Settings) -> Option<Original> {
    let of = |wanted: &str| said.iter().find(|(name, _)| name == wanted).map(|(_, text)| text);
    let content = ContentHash::parse_hex(of("Content")?)?;
    let name = of("File").cloned().unwrap_or_default();
    let degrees = of("Rotation").and_then(|text| text.trim().parse().ok());
    let rotation = degrees.and_then(Rotation::from_degrees).unwrap_or_default();
    let mut develop = Develop::default();
    let settings = said
        .into_iter()
        .filter(|(name, _)| !matches!(name.as_str(), "Content" | "File" | "Rotation"))
        .filter(|(name, text)| !develop::take(&mut develop, name, text))
        .collect();
    Some(Original { name, content, rotation, develop, settings })
}
