use super::*;

#[test]
fn only_a_whole_packet_of_this_kind_is_one() {
    let whole = write(None, &rich());
    let cut: String = whole.chars().take(200).collect();
    let bare = r#"<r:RDF xmlns:r="http://www.w3.org/1999/02/22-rdf-syntax-ns#"/>"#;
    assert!(is_packet(&whole) && is_packet(bare));
    let empty = r#"<x:xmpmeta xmlns:x="adobe:ns:meta/"/>"#;
    let within = format!("<html>{bare}</html>");
    for not in ["", "junk", &cut, empty, &within] {
        assert!(!is_packet(not), "{not}");
    }
}

#[test]
fn what_only_names_the_packet_is_no_property_of_it() {
    let text = "<rdf:Description xmlns:rdf='http://www.w3.org/1999/02/22-rdf-syntax-ns#' \
        xmlns:x='urn:x' rdf:about='' x:Rating='4'/>";
    let document = crate::xml::parse(text).expect("read");
    let found = crate::xmp::found::fields(document.root().expect("an element"));
    assert_eq!(found.iter().map(|(name, _)| name.local.as_str()).collect::<Vec<_>>(), ["Rating"]);
}
