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
