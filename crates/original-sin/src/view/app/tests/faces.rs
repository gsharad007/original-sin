//! Finding, grouping and naming faces, and boxes round them in the viewer.

use eframe::egui::{self, Key};
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sin_catalog::{Area, Collection};
use sin_faces::Signature;
use sin_sight::faces::{Group, Searched, Spotted};

use super::{Field, State, harness, idle_app, press, press_tool};
use crate::app::library as lib;
use crate::gallery::Key as Picture;

const FACE: Area = Area { x: 5000, y: 4000, w: 2000, h: 2500 };

/// The library with one face found on each photo, those of the two photos
/// gathered into a group guessed to be Ada.
fn with_faces() -> Harness<'static, State> {
    let mut app = idle_app();
    let signature = Signature::made_up(0.0).expect("signature");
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

/// The library with that group on show.
fn showing_ada() -> Harness<'static, State> {
    let mut harness = with_faces();
    harness.get_all_by_label("Faces").last().expect("the tab").click();
    harness.run();
    press(&mut harness, "Ada?   2");
    harness
}

/// The field that names the group on show.
fn who<'a>(harness: &'a Harness<'static, State>) -> egui_kittest::Node<'a> {
    let mut fields = harness.get_all_by_role(Role::TextInput);
    let named = fields.find(|field| field.rect().min.y > 28.0 && field.rect().max.y < 60.0);
    named.expect("in the row above the grid")
}

fn named(harness: &Harness<'static, State>, name: &str) -> usize {
    let entries = harness.state().app.library.catalog.entries();
    entries.iter().filter(|entry| entry.meta.people.iter().any(|f| f.name == name)).count()
}

#[test]
fn faces_are_found_from_the_tools_menu() {
    let mut harness = with_faces();
    press_tool(&mut harness, "Find and group faces");
    let sent = &harness.state().sent;
    assert!(sent.iter().any(|c| matches!(c, crate::app::Cmd::Library(lib::Cmd::FindFaces(_)))));
}

#[test]
fn a_group_is_named_from_the_bar_above_it() {
    let mut harness = showing_ada();
    harness.get_by_label("2 faces that look like one person.");
    assert_eq!(harness.state().app.library.shown.len(), 2);
    who(&harness).click();
    harness.run();
    who(&harness).type_text("Bo");
    harness.run();
    harness.key_press(Key::Enter);
    harness.run();
    assert_eq!(named(&harness, "Bo"), 2);
    assert!(harness.state().app.library.viewer.is_none(), "Enter named them and no more");
    assert_eq!(harness.state().app.library.collection, Collection::Person("Bo".into()));
}

#[test]
fn the_guess_names_the_group_in_one_click() {
    let mut harness = showing_ada();
    press(&mut harness, "They are Ada");
    assert_eq!(named(&harness, "Ada"), 2);
}

/// Photo b open in the viewer, with a 400 x 300 picture loaded.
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
    harness.get_all_by_label("Faces").next().expect("in the heading").click();
    harness.run();
    assert!(harness.state().app.library.faces.boxes);
    let middle = egui::pos2(606.0, 360.0);
    harness.hover_at(middle);
    harness.run();
    let is_asked = |harness: &Harness<'static, State>| {
        super::drawn::words(harness).iter().any(|(word, _)| word == "Click to name")
    };
    assert!(is_asked(&harness));
    harness.state_mut().app.library.retouch.brush = Some(lib::retouch::Brush::RedEye);
    harness.run();
    assert!(!is_asked(&harness), "a brush in hand works on the photo");
    harness.state_mut().app.library.retouch.brush = None;
    harness.run();
    harness.drag_at(middle);
    harness.drop_at(middle);
    harness.run();
    assert_eq!(harness.state().app.library.faces.picked, Some(FACE));
    harness.event(egui::Event::Text("Cy".into()));
    harness.run();
    assert_eq!(harness.state().app.library.draft(Field::Person), "Cy", "ready to be typed");
    harness.key_press(Key::Escape);
    harness.run();
    super::reach::strike(&mut harness, &[Key::Semicolon]);
    let name = crate::view::reach::letters_at(&harness.ctx, middle).expect("letters");
    for letter in name.to_uppercase().chars() {
        let key = Key::from_name(&letter.to_string()).expect("key");
        super::reach::strike(&mut harness, &[key]);
    }
    assert_eq!(harness.state().app.library.faces.picked, None, "let go by its letters");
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
    let mut harness = showing_ada();
    harness.get_by_role_and_label(Role::Button, "a.jpg").click();
    harness.run();
    press(&mut harness, "Not this person");
    assert_eq!(left_and_saved(&harness), (1, true));
    harness.get_by_label("One face left in this group.");
}

#[test]
fn a_wrong_face_is_taken_out_of_the_group_from_its_menu() {
    let mut harness = showing_ada();
    harness.get_by_role_and_label(Role::Button, "b.jpg").click_secondary();
    harness.run();
    let menu = harness.get_all_by_label("Not this person").last().expect("in the menu");
    menu.click();
    harness.run();
    assert_eq!(left_and_saved(&harness), (1, true));
}
