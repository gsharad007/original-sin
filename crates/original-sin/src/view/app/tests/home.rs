//! The dialog that lets the phones at home look at the library.

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::{State, harness, idle_app, show_tool, tool};
use crate::app::home::{Cmd, Doorway, Msg};
use crate::app::{Cmd as AppCmd, Tab};

const PHONES: &str = "Phones at home\u{2026}";
const SWITCH: &str = "Let phones and computers at home look at this library";
const IMPORT: &str = "Import what was sent\u{2026}";

fn sent(harness: &Harness<'static, State>) -> Vec<String> {
    let sent = harness.state().sent.iter();
    sent.filter_map(|command| match command {
        AppCmd::Home(command) => Some(format!("{command:?}")),
        _ => None,
    })
    .collect()
}

fn tell(harness: &mut Harness<'static, State>, msg: Msg) {
    let commands = harness.state_mut().app.step(msg.into());
    harness.state_mut().sent.extend(commands);
    harness.run();
}

fn open() -> Harness<'static, State> {
    let mut harness = harness(idle_app());
    show_tool(&mut harness, PHONES);
    tool(&harness, PHONES).expect("tool").click();
    harness.run();
    harness
}

fn doorway() -> Doorway {
    Doorway {
        code: "abcdefgh".into(),
        spelled: "abcd efgh".into(),
        address: Some("http://192.168.1.7:8420".into()),
        link: Some("http://192.168.1.7:8420/?code=abcdefgh".into()),
        square: vec![vec![true, false], vec![false, true]],
    }
}

#[test]
fn the_address_and_code_show_once_it_is_switched_on_and_nothing_moves() {
    let mut harness = open();
    let place = |harness: &Harness<'static, State>| harness.get_by_label("Close").rect();
    let shut = place(&harness);
    harness.get_by_label(SWITCH).click();
    harness.run();
    assert_eq!(sent(&harness), ["Count", &format!("{:?}", Cmd::Open(String::new()))]);
    tell(&mut harness, Msg::Opened(Ok(doorway())));
    harness.get_by_label("http://192.168.1.7:8420");
    harness.get_by_label("abcd efgh");
    harness.get_by_label("A square to scan with a phone's camera");
    assert_eq!(place(&harness), shut);
    harness.get_by_label("New code").click();
    harness.run();
    assert_eq!(sent(&harness).last(), Some(&format!("{:?}", Cmd::Open(String::new()))));
    tell(&mut harness, Msg::Opened(Err("The port is taken.".into())));
    harness.get_by_label("The port is taken.");
    assert_eq!(place(&harness), shut);
}

#[test]
fn a_computer_on_no_network_says_so() {
    let mut harness = open();
    harness.get_by_label(SWITCH).click();
    harness.run();
    let nowhere = Doorway { address: None, link: None, square: Vec::new(), ..doorway() };
    tell(&mut harness, Msg::Opened(Ok(nowhere)));
    harness.get_by_label("This computer is on no home network.");
}

#[test]
fn what_phones_sent_is_imported_like_any_folder() {
    let mut harness = open();
    harness.get_by_label(IMPORT).click();
    harness.run();
    assert_eq!(sent(&harness), ["Count"], "nothing waits");
    tell(&mut harness, Msg::Waiting(3));
    harness.get_by_label("3 files sent from phones wait to be imported.");
    harness.get_by_label(IMPORT).click();
    harness.run();
    assert_eq!(sent(&harness), ["Count", "Gather"]);
    tell(&mut harness, Msg::Gathered(Ok("/sent".into())));
    assert_eq!(harness.state().app.tab, Tab::Import);
    assert!(harness.query_by_label(SWITCH).is_none(), "the dialog has gone");
}

#[test]
fn the_import_page_offers_it_too() {
    let mut app = idle_app();
    app.tab = Tab::Import;
    let mut harness = harness(app);
    harness.get_by_label("Send from a phone\u{2026}").click();
    harness.run();
    harness.get_by_label(SWITCH);
    harness.get_by_label("Close").click();
    harness.run();
    assert!(harness.query_by_label(SWITCH).is_none());
}
