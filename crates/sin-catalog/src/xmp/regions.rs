use super::found::{container_of, named_face};
use super::{MWG_RS, PREFIXES, RDF};
use crate::meta::{Area, Meta};
use crate::xml::{Element, Node, escaped};

/// What a packet's face regions hold that this app does not read, to be
/// kept beside the faces it writes.
#[derive(Debug, Default)]
pub(super) struct Foreign {
    /// Regions that are not named faces: unnamed ones, pets, focus points
    /// and barcodes.
    regions: Vec<Element>,
    /// What stands beside the list of them, such as the size of the photo
    /// they were measured on.
    beside: Vec<Element>,
}

impl Foreign {
    pub(super) const fn is_empty(&self) -> bool {
        self.regions.is_empty()
    }

    /// Adds what a description's `mwg-rs:Regions` holds.
    pub(super) fn take(&mut self, description: &Element) {
        for regions in description.elements().filter(|e| e.name.is(MWG_RS, "Regions")) {
            let whole = regions.elements().find(|e| e.name.is(RDF, "Description"));
            let (lists, beside): (Vec<&Element>, Vec<&Element>) =
                whole.unwrap_or(regions).elements().partition(|e| e.name.is(MWG_RS, "RegionList"));
            let listed = lists.into_iter().filter_map(container_of).flat_map(Element::elements);
            self.regions.extend(listed.filter(|li| is_unread(li)).map(standing_alone));
            self.beside.extend(beside.into_iter().map(standing_alone));
        }
    }
}

/// Whether this is a region that is not a named face.
fn is_unread(region: &Element) -> bool {
    region.name.is(RDF, "li") && named_face(region).is_none()
}

/// The element with every prefix declared that the description it is put
/// in does not declare the same.
fn standing_alone(element: &Element) -> Element {
    let ours = |(prefix, ns): &(String, String)| PREFIXES.contains(&(prefix.as_str(), ns.as_str()));
    let missing = element.unbound().into_iter().filter(|bound| !ours(bound));
    element.clone().declaring(missing)
}

/// The named faces that have a place in the photo, and the regions of
/// other tools; none if there are neither.
pub(super) fn regions(meta: &Meta, foreign: &Foreign) -> Option<Element> {
    let placed = meta.people.iter().filter_map(|f| Some((f.name.as_str(), f.area?)));
    let ours = placed.map(|(name, area)| region(name, area));
    let listed: Vec<Element> = ours.chain(foreign.regions.iter().cloned()).collect();
    if listed.is_empty() {
        return None;
    }
    let holding = |outer: Element, inner: Element| outer.with(Node::Element(inner));
    let bag = listed.into_iter().fold(Element::new("rdf:Bag", RDF, vec![]), holding);
    let list = Element::new("mwg-rs:RegionList", MWG_RS, vec![]).with(Node::Element(bag));
    let resource = vec![("rdf:parseType".to_owned(), "Resource".to_owned())];
    let whole = Element::new("mwg-rs:Regions", MWG_RS, resource);
    Some(foreign.beside.iter().cloned().chain([list]).fold(whole, holding))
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
