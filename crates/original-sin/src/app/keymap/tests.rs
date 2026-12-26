//! Keys given, heard, kept as text, and in each other's way.

use super::*;

#[test]
fn own_keys_go_before_the_set_and_are_remembered() {
    let mut app = App::default();
    let give = |id: &str, keys: &[&str]| {
        let keys = keys.iter().copied().map(str::to_owned).collect();
        Msg::Give(vec![(id.to_owned(), keys)])
    };
    drop(app.rekey(Msg::Start(Scheme::Lightroom)));
    drop(app.rekey(give("mark.pick", &["K", "G P"])));
    drop(app.rekey(give("mark.reject", &[])));
    assert_eq!(app.keymap.keys("mark.pick", &["P"]), ["K", "G P"]);
    assert_eq!(app.keymap.keys("mark.reject", &["X"]), [""; 0]);
    assert_eq!(app.keymap.keys("no.such", &["Y"]), ["Y"]);
    assert_ne!(app.keymap.keys("edit.panel", &["E"]), ["E"]);
    assert_eq!(Keymap::from_text(&app.keymap.to_text()), app.keymap);
    drop(app.rekey(Msg::Usual("mark.pick".to_owned())));
    assert_eq!(app.keymap.keys("mark.pick", &["P"]), ["P"]);
    assert_eq!(Keymap::from_text(""), Keymap::default());
}

#[test]
fn keys_pressed_while_waiting_make_a_sequence() {
    let mut app = App::default();
    drop(app.rekey(Msg::Heard("A".to_owned())));
    assert_eq!(app.changing, None);
    for msg in [Msg::Change(true), Msg::Search("pick".to_owned())] {
        drop(app.rekey(msg));
    }
    drop(app.rekey(Msg::Listen(Some("mark.pick".to_owned()))));
    let heard = |app: &mut App, key: &str| {
        drop(app.rekey(Msg::Heard(key.to_owned())));
        app.changing.as_ref().and_then(|c| c.listening.clone()).map(|(_, heard)| heard)
    };
    assert_eq!(heard(&mut app, "G").as_deref(), Some("G"));
    assert_eq!(heard(&mut app, "Ctrl+A").as_deref(), Some("G Ctrl+A"));
    drop(app.rekey(Msg::Again));
    assert_eq!(heard(&mut app, "B").as_deref(), Some("B"));
    drop(app.rekey(Msg::Give(Vec::new())));
    let changing = app.changing.expect("still changing");
    assert!(changing.listening.is_none() && changing.query == "pick");
}

#[test]
fn a_key_stands_in_the_way_of_what_begins_with_it() {
    assert!(clash("G", "G A") && clash("G A", "G") && clash("G", "G"));
    assert!(!clash("G A", "G B") && !clash("Shift+G", "Shift+GA") && !clash("F1", "F12"));
}
