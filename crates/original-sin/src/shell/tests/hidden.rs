//! What goes on while the window is minimised.

use super::*;

#[test]
fn what_comes_in_is_taken_while_the_window_is_not_drawn() {
    let mut shell = shell();
    let outbox = shell.outbox.clone();
    outbox.send(merge::Msg::Picked(Side::Library, "/photos".into()).into()).expect("sent");
    shell.take(&egui::Context::default());
    assert_eq!(shell.app.library_root(), Some("/photos".into()));
}
