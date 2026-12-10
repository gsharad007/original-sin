//! Finding, grouping and naming faces, and boxes round them in the viewer.

use eframe::egui::{self, Key};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sin_catalog::{Area, Collection};
use sin_faces::Signature;
use sin_library::faces::{Group, Searched, Spotted};

use super::{State, harness, library_app};
use crate::app::library as lib;
use crate::gallery::Key as Picture;

const FACE: Area = Area { x: 5000, y: 4000, w: 2000, h: 2500 };

fn press(harness: &mut Harness<'static, State>, label: &str) {
    harness.get_by_label(label).click();
    harness.run();
}

/// The library with one face found on each photo, those of the two photos
/// gathered into a group guessed to be Ada.
fn with_faces() -> Harness<'static, State> {
    let mut app = library_app();
    app.library.tasks.finish(crate::app::tasks::Kind::Export);
    let values: Vec<f32> = (0..128_u8).map(|i| f32::from(i).sin()).collect();
    let signature = Signature::new(&values).expect("signature");
    let found: Vec<_> = app
        .library
        .catalog
        .entries()
        .iter()
        .map(|entry| {
            let spotted = Spotted { area: FACE, signature: Some(signature.clone()), apart: false };
            (entry.facts.content, Searched { recognised: true, faces: vec![spotted] })
        })
        .collect();
    app.library.faces.index.extend(found);
    let faces = vec![("a.jpg".into(), FACE), ("b.jpg".into(), FACE)];
    app.library.faces.groups = vec![Group { faces, guess: Some("Ada".into()) }];
    harness(app)
}

fn named(harness: &Harness<'static, State>, name: &str) -> usize {
    let entries = harness.state().app.library.catalog.entries();
    entries.iter().filter(|entry| entry.meta.people.iter().any(|f| f.name == name)).count()
}

#[test]
fn faces_are_found_from_the_tools_menu() {
    let mut harness = with_faces();
    press(&mut harness, "Tools");
    press(&mut harness, "Find and group faces");
    let sent = &harness.state().sent;
    assert!(sent.iter().any(|c| matches!(c, crate::app::Cmd::Library(lib::Cmd::FindFaces(_)))));
}

#[test]
fn a_group_is_named_from_the_bar_above_it() {
    let mut harness = with_faces();
    press(&mut harness, "Unnamed faces (1)");
    press(&mut harness, "Ada?   2");
    harness.get_by_label("2 faces that look like one person.");
    assert_eq!(harness.state().app.library.shown.len(), 2);
    harness.get_by_role_and_label(Role::TextInput, "Who is this?").click();
    harness.run();
    harness.get_by_role_and_label(Role::TextInput, "Who is this?").type_text("Bo");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(named(&harness, "Bo"), 2);
    assert!(harness.state().app.library.viewer.is_none(), "Enter named them and no more");
    assert_eq!(harness.state().app.library.collection, Collection::Person("Bo".into()));
}

#[test]
fn the_guess_names_the_group_in_one_click() {
    let mut harness = with_faces();
    press(&mut harness, "Unnamed faces (1)");
    press(&mut harness, "Ada?   2");
    press(&mut harness, "They are Ada");
    assert_eq!(named(&harness, "Ada"), 2);
}

/// Photo b open in the viewer, with a 400 × 300 picture loaded.
fn viewing_b() -> Harness<'static, State> {
    let mut harness = with_faces();
    let entries = harness.state().app.library.catalog.entries();
    let b = entries.iter().position(|e| e.name() == "b.jpg").expect("b");
    drop(harness.state_mut().app.step(lib::viewer::Msg::Open(b).into()));
    let entry = harness.state().app.library.catalog.get(b).expect("entry").clone();
    let image = egui::ColorImage::filled([400, 300], egui::Color32::GRAY);
    let texture = harness.ctx.load_texture("b", image, egui::TextureOptions::LINEAR);
    harness.state_mut().gallery.insert(Picture::thumb(&entry), texture);
    harness.run();
    harness
}

#[test]
fn the_viewer_outlines_faces_and_a_click_picks_one() {
    let mut harness = viewing_b();
    press(&mut harness, "Faces");
    assert!(harness.state().app.library.faces.boxes);
    let panel = harness.get_by_label("Info").rect().min.x;
    let middle = egui::pos2(panel / 2.0, 445.0);
    harness.hover_at(middle);
    harness.run();
    harness.drag_at(middle);
    harness.drop_at(middle);
    harness.run();
    assert_eq!(harness.state().app.library.faces.picked, Some(FACE));
    harness.key_press(Key::N);
    harness.run();
    assert!(!harness.state().app.library.faces.boxes);
}

/// How many faces are left in the group on show, and whether the faces
/// index was saved.
fn left_and_saved(harness: &Harness<'static, State>) -> (usize, bool) {
    let library = &harness.state().app.library;
    let left = library.faces.chosen_group().map_or(0, |group| group.faces.len());
    let sent = &harness.state().sent;
    (left, sent.iter().any(|c| matches!(c, crate::app::Cmd::Library(lib::Cmd::SaveFaces(_)))))
}

#[test]
fn a_wrong_face_is_taken_out_of_the_group_from_the_bar() {
    let mut harness = with_faces();
    press(&mut harness, "Unnamed faces (1)");
    press(&mut harness, "Ada?   2");
    harness.get_by_role_and_label(Role::Button, "a.jpg").click();
    harness.run();
    press(&mut harness, "Not this person");
    assert_eq!(left_and_saved(&harness), (1, true));
    harness.get_by_label("One face left in this group.");
}

#[test]
fn a_wrong_face_is_taken_out_of_the_group_from_its_menu() {
    let mut harness = with_faces();
    press(&mut harness, "Unnamed faces (1)");
    press(&mut harness, "Ada?   2");
    harness.get_by_role_and_label(Role::Button, "b.jpg").click_secondary();
    harness.run();
    let menu = harness.get_all_by_label("Not this person").last().expect("in the menu");
    menu.click();
    harness.run();
    assert_eq!(left_and_saved(&harness), (1, true));
}
