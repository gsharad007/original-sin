//! Watch them grow: opened from the button on a person's photos or from
//! the Tools menu, set up, and made in the background.

use eframe::egui;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use sin_catalog::{Albums, Area, Catalog, Collection, Face};

use super::{State, harness};
use crate::app::App;
use crate::app::library::{self as lib, browse, testing::entry};

/// Three photos of Ana, a day apart, with her photos shown or all.
fn ana(shown: Collection) -> Harness<'static, State> {
    let photos = ["a.jpg", "b.jpg", "c.jpg"].iter().zip(1..).map(|(name, day)| {
        let mut photo = entry(name, &format!("2024:03:{day:02} 10:00:00"));
        let area = Area { x: 5000, y: 4000, w: 3000, h: 3000 };
        photo.meta.people.push(Face { name: "Ana".into(), area: Some(area) });
        photo
    });
    let mut app = App::default();
    app.library.root = Some("/lib".into());
    app.library.adopt(Catalog::new(photos.collect(), Albums::default()), None);
    drop(app.library.on(lib::Msg::Browse(browse::Msg::Show(shown))));
    harness(app)
}

fn press(harness: &mut Harness<'static, State>, label: &str) {
    harness.get_by_label(label).click();
    harness.run();
}

#[test]
fn her_photos_offer_a_video_of_her_growing_made_in_the_background() {
    let mut harness = ana(Collection::Person("Ana".into()));
    press(&mut harness, "\u{25b6} Watch Ana grow");
    assert!(harness.query_by_label("Watch Ana grow").is_some());
    assert!(harness.query_by_label_contains("3 photos, one a day at most").is_some());
    assert!(harness.query_by_label_contains("About 0:04 long").is_some());
    press(&mut harness, "Slow");
    assert!(harness.query_by_label_contains("About 0:05 long").is_some());
    press(&mut harness, "Make video");
    let sent = &harness.state().sent;
    let made = sent.iter().find_map(|command| match command {
        crate::app::Cmd::Library(lib::Cmd::Grow(making)) => Some(making),
        _ => None,
    });
    let making = made.expect("the video is made");
    assert_eq!((making.person.as_str(), making.photos.len()), ("Ana", 3));
    assert_eq!(making.options.pace.name, "Slow");
    assert!(harness.query_by_label("Watch Ana grow").is_none(), "the dialog closes");
}

#[test]
fn anyone_named_twice_can_be_watched_from_the_tools_menu() {
    let mut harness = ana(Collection::All);
    assert!(harness.query_by_label("\u{25b6} Watch Ana grow").is_none(), "only on her own photos");
    press(&mut harness, "Tools");
    press(&mut harness, "Watch someone grow");
    press(&mut harness, "Ana");
    assert!(harness.query_by_label("Watch Ana grow").is_some());
    press(&mut harness, "Cancel");
    assert_eq!(harness.state().app.library.growing.person, None);
}

#[test]
fn keys_go_to_the_dialog_not_the_photos_behind_it() {
    let mut harness = ana(Collection::Person("Ana".into()));
    press(&mut harness, "\u{25b6} Watch Ana grow");
    harness.key_press(egui::Key::Num5);
    harness.key_press(egui::Key::Enter);
    harness.run();
    let library = &harness.state().app.library;
    assert!(library.viewer.is_none(), "Enter made the video and opened no photo");
    assert!(library.catalog.entries().iter().all(|entry| entry.meta.rating.stars() == 0));
    assert!(
        harness
            .state()
            .sent
            .iter()
            .any(|c| matches!(c, crate::app::Cmd::Library(lib::Cmd::Grow(_))))
    );
}
