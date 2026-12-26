//! A small namespace-aware XML tree that keeps every node it does not
//! understand, so a sidecar written by another tool survives an edit.

use std::collections::{BTreeMap, BTreeSet};

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Name {
    pub raw: String,
    pub ns: Option<String>,
    pub local: String,
}

impl Name {
    pub(crate) fn is(&self, ns: &str, local: &str) -> bool {
        self.ns.as_deref() == Some(ns) && self.local == local
    }

    fn is_declaration(&self) -> bool {
        declared(&self.raw).is_some()
    }

    fn prefix(&self) -> &str {
        self.raw.split_once(':').map_or("", |(prefix, _)| prefix)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Attr {
    pub name: Name,
    pub raw_value: String,
}

impl Attr {
    pub(crate) fn value(&self) -> String {
        unescaped(&self.raw_value)
    }

    pub(crate) fn is_declaration(&self) -> bool {
        self.name.is_declaration()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Node {
    Element(Element),
    Text(String),
    Raw(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Element {
    pub name: Name,
    pub attrs: Vec<Attr>,
    pub children: Vec<Node>,
}

impl Element {
    pub(crate) fn new(raw: &str, ns: &str, attrs: Vec<(String, String)>) -> Self {
        let local = raw.rsplit(':').next().unwrap_or(raw).to_owned();
        let name = Name { raw: raw.to_owned(), ns: Some(ns.to_owned()), local };
        let attrs = attrs
            .into_iter()
            .map(|(raw, value)| Attr { name: plain_name(&raw), raw_value: escaped(&value) })
            .collect();
        Self { name, attrs, children: Vec::new() }
    }

    pub(crate) fn with(mut self, child: Node) -> Self {
        self.children.push(child);
        self
    }

    /// Every prefix this element and those inside it use without declaring
    /// it, with its namespace.
    pub(crate) fn unbound(&self) -> BTreeMap<String, String> {
        let attrs = self.attrs.iter().filter(|a| !a.is_declaration()).map(|a| &a.name);
        let names = std::iter::once(&self.name).chain(attrs).filter(|n| n.prefix() != "xml");
        let own = names.filter_map(|n| Some((n.prefix().to_owned(), n.ns.clone()?)));
        let here: BTreeSet<&str> =
            self.attrs.iter().filter_map(|a| declared(&a.name.raw)).collect();
        let all = self.elements().flat_map(Self::unbound).chain(own);
        all.filter(|(prefix, _)| !here.contains(prefix.as_str())).collect()
    }

    /// This element declaring these prefixes too.
    pub(crate) fn declaring(mut self, prefixes: impl Iterator<Item = (String, String)>) -> Self {
        self.attrs.extend(prefixes.map(|(prefix, ns)| {
            let raw = format!("xmlns:{prefix}");
            Attr { name: plain_name(raw.trim_end_matches(':')), raw_value: escaped(&ns) }
        }));
        self
    }

    pub(crate) fn elements(&self) -> impl Iterator<Item = &Self> {
        self.children.iter().filter_map(|node| match node {
            Node::Element(element) => Some(element),
            _ => None,
        })
    }

    pub(crate) fn attr(&self, ns: &str, local: &str) -> Option<String> {
        self.attrs.iter().find(|a| a.name.is(ns, local)).map(Attr::value)
    }

    pub(crate) fn text(&self) -> String {
        self.children
            .iter()
            .filter_map(|node| match node {
                Node::Text(raw) => Some(unescaped(raw)),
                _ => None,
            })
            .collect()
    }

    pub(crate) fn descendants(&self) -> Vec<&Self> {
        let mut found = Vec::new();
        for child in self.elements() {
            found.push(child);
            found.extend(child.descendants());
        }
        found
    }

    pub(crate) fn find_mut(&mut self, ns: &str, local: &str) -> Option<&mut Self> {
        if self.name.is(ns, local) {
            return Some(self);
        }
        self.children.iter_mut().find_map(|node| match node {
            Node::Element(element) => element.find_mut(ns, local),
            _ => None,
        })
    }
}

fn plain_name(raw: &str) -> Name {
    let local = raw.rsplit(':').next().unwrap_or(raw).to_owned();
    Name { raw: raw.to_owned(), ns: None, local }
}

pub(crate) fn unescaped(raw: &str) -> String {
    quick_xml::escape::unescape(raw).map_or_else(|_| raw.to_owned(), std::borrow::Cow::into_owned)
}

pub(crate) fn escaped(text: &str) -> String {
    quick_xml::escape::escape(text).into_owned()
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Document {
    pub nodes: Vec<Node>,
}

impl Document {
    pub(crate) fn root_mut(&mut self) -> Option<&mut Element> {
        self.nodes.iter_mut().find_map(|node| match node {
            Node::Element(element) => Some(element),
            _ => None,
        })
    }

    pub(crate) fn root(&self) -> Option<&Element> {
        self.nodes.iter().find_map(|node| match node {
            Node::Element(element) => Some(element),
            _ => None,
        })
    }

    pub(crate) fn render(&self) -> String {
        let mut out = String::new();
        self.nodes.iter().for_each(|node| render_node(&mut out, node));
        out
    }
}

fn render_node(out: &mut String, node: &Node) {
    match node {
        Node::Text(raw) | Node::Raw(raw) => out.push_str(raw),
        Node::Element(element) => render_element(out, element),
    }
}

fn render_element(out: &mut String, element: &Element) {
    out.push('<');
    out.push_str(&element.name.raw);
    for attr in &element.attrs {
        out.push(' ');
        out.push_str(&attr.name.raw);
        out.push_str("=\"");
        out.push_str(&attr.raw_value);
        out.push('"');
    }
    if element.children.is_empty() {
        out.push_str("/>");
        return;
    }
    out.push('>');
    element.children.iter().for_each(|node| render_node(out, node));
    out.push_str("</");
    out.push_str(&element.name.raw);
    out.push('>');
}

#[derive(Default)]
struct Builder {
    scopes: Vec<Vec<(String, String)>>,
    open: Vec<Element>,
    done: Vec<Node>,
}

impl Builder {
    fn resolve(&self, raw: &str, is_attr: bool) -> Name {
        let (prefix, local) = raw.split_once(':').unwrap_or(("", raw));
        let looked_up =
            (!is_attr || !prefix.is_empty()).then(|| self.namespace_of(prefix)).flatten();
        let local = if prefix.is_empty() { raw } else { local };
        Name { raw: raw.to_owned(), ns: looked_up, local: local.to_owned() }
    }

    fn namespace_of(&self, prefix: &str) -> Option<String> {
        if prefix == "xml" {
            return Some("http://www.w3.org/XML/1998/namespace".to_owned());
        }
        self.scopes
            .iter()
            .rev()
            .flat_map(|scope| scope.iter().rev())
            .find(|(bound, _)| bound == prefix)
            .map(|(_, uri)| uri.clone())
    }

    fn start(&mut self, tag: &BytesStart<'_>) -> Option<Element> {
        let raw: Vec<(String, String)> = tag
            .attributes()
            .with_checks(false)
            .map(|a| a.map(|a| (a.key.as_ref().to_owned(), a.value.into_owned())))
            .collect::<Result<_, _>>()
            .ok()?;
        let scope = raw
            .iter()
            .filter_map(|(key, value)| declared(key).map(|p| (p.to_owned(), unescaped(value))))
            .collect();
        self.scopes.push(scope);
        let attrs = raw
            .into_iter()
            .map(|(key, value)| Attr {
                name: self.resolve(&key, true),
                raw_value: value.replace('"', "&quot;"),
            })
            .collect();
        Some(Element { name: self.resolve(tag.name().as_ref(), false), attrs, children: vec![] })
    }

    fn push(&mut self, node: Node) {
        match self.open.last_mut() {
            Some(parent) => parent.children.push(node),
            None => self.done.push(node),
        }
    }

    fn close(&mut self) -> Option<()> {
        let element = self.open.pop()?;
        self.scopes.pop();
        self.push(Node::Element(element));
        Some(())
    }

    fn take(&mut self, event: Event<'_>) -> Option<bool> {
        match event {
            Event::Start(tag) => {
                let element = self.start(&tag)?;
                self.open.push(element);
            }
            Event::Empty(tag) => {
                let element = self.start(&tag)?;
                self.scopes.pop();
                self.push(Node::Element(element));
            }
            Event::End(_) => self.close()?,
            Event::Eof => return Some(false),
            other => self.push(leaf(&other)),
        }
        Some(true)
    }
}

fn declared(key: &str) -> Option<&str> {
    if key == "xmlns" { Some("") } else { key.strip_prefix("xmlns:") }
}

fn leaf(event: &Event<'_>) -> Node {
    match event {
        Event::Text(text) => Node::Text(text.to_string()),
        Event::GeneralRef(reference) => Node::Text(format!("&{};", &**reference)),
        Event::CData(data) => Node::Raw(format!("<![CDATA[{}]]>", &**data)),
        Event::Comment(text) => Node::Raw(format!("<!--{}-->", &**text)),
        Event::Decl(decl) => Node::Raw(format!("<?{}?>", &**decl)),
        Event::PI(pi) => Node::Raw(format!("<?{}?>", &**pi)),
        Event::DocType(text) => Node::Raw(format!("<!DOCTYPE {}>", &**text)),
        _ => Node::Raw(String::new()),
    }
}

pub(crate) fn parse(text: &str) -> Option<Document> {
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(false);
    let mut builder = Builder::default();
    while builder.take(reader.read_event().ok()?)? {}
    builder.open.is_empty().then_some(Document { nodes: builder.done })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<?xml version="1.0"?><!-- keep --><a:root xmlns:a="urn:a" xmlns="urn:d"><a:x a:k="1 &amp; 2">t &lt; u</a:x><plain k="v"/><![CDATA[raw]]></a:root>"#;

    #[test]
    fn a_document_renders_back_to_its_own_text() {
        let document = parse(SAMPLE).expect("parse");
        assert_eq!(document.render(), SAMPLE);
    }

    #[test]
    fn a_double_quote_inside_single_quotes_is_escaped() {
        let document = parse(r#"<a k='the "old" barn'/>"#).expect("parse");
        assert_eq!(document.render(), r#"<a k="the &quot;old&quot; barn"/>"#);
        let again = parse(&document.render()).expect("parses again");
        assert_eq!(again.root().expect("root").attrs[0].value(), r#"the "old" barn"#);
    }

    #[test]
    fn names_resolve_through_their_scope() {
        let document = parse(SAMPLE).expect("parse");
        let root = document.root().expect("root");
        assert!(root.name.is("urn:a", "root"));
        let children: Vec<_> = root.elements().collect();
        assert!(children[0].name.is("urn:a", "x"));
        assert_eq!(children[0].attr("urn:a", "k").as_deref(), Some("1 & 2"));
        assert_eq!(children[0].text(), "t < u");
        assert!(children[1].name.is("urn:d", "plain"));
        assert_eq!(children[1].attrs[0].name.ns, None);
    }

    #[test]
    fn broken_documents_are_refused() {
        assert!(parse("<a><b></a>").is_none());
        assert!(parse("<a>").is_none());
    }

    #[test]
    fn built_elements_escape_their_values() {
        let element = Element::new("p:e", "urn:p", vec![("p:v".into(), "a\"<b".into())])
            .with(Node::Text(escaped("x & y")));
        let document = Document { nodes: vec![Node::Element(element)] };
        assert_eq!(document.render(), r#"<p:e p:v="a&quot;&lt;b">x &amp; y</p:e>"#);
    }
}
