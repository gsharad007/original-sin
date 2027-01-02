use super::reach::strike;
use super::*;

#[test]
fn the_photo_and_tools_menus_send_their_commands() {
    let mut harness = harness(library_app());
    harness.get_by_role_and_label(Role::Button, "b.jpg").click_secondary();
    harness.run();
    harness.get_by_label("Pick (P)").click();
    harness.run();
    let b = harness.state().app.library.catalog.entries().iter().position(|e| e.name() == "b.jpg");
    let flag = b.map(|at| harness.state().app.library.catalog.entries()[at].meta.flag);
    assert_eq!(flag, Some(Flag::Picked));
    let mut harness = self::harness(library_app());
    press_tool(&mut harness, "Find copies and look-alikes");
    assert!(harness.state().app.library.tasks.is_running(Kind::LookAlikes));
}

#[test]
fn the_photo_menu_rates_and_opens_the_editor() {
    let mut harness = focused_on_a();
    harness.get_by_role_and_label(Role::Button, "a.jpg").click_secondary();
    harness.run();
    harness.get_by_label("Rating").hover();
    harness.run();
    harness.get_by_label("\u{2605}\u{2605}\u{2605} (3)").click();
    harness.run();
    assert_eq!(Some(a_meta(&harness).rating), Rating::new(3));
    harness.get_by_role_and_label(Role::Button, "a.jpg").click_secondary();
    harness.run();
    press(&mut harness, "Edit (E)");
    assert!(harness.state().app.library.viewer.is_some());
}

#[test]
fn the_export_format_is_chosen_in_its_settings() {
    let mut harness = focused_on_a();
    hover_tool(&mut harness, "Export settings");
    let picked = ["JPEG", "Bottom right", "Its details, but not where it was taken"];
    assert_eq!(marked(&harness, Role::RadioButton), picked);
    harness.get_by_label("PNG").click();
    harness.run();
    assert_eq!(harness.state().app.library.format, sin_output::export::Format::Png);
}

#[test]
fn a_web_gallery_is_titled_in_its_settings_and_asks_where_to_go() {
    let mut harness = focused_on_a();
    hover_tool(&mut harness, "Sharing settings");
    harness.get_by_label_contains("Title of web galleries and Drive folders");
    harness.get_by_label("Make a web gallery\u{2026}").click();
    harness.run();
    let asked = asked_for(&harness, |command| {
        matches!(
            command,
            crate::app::Cmd::Library(lib::Cmd::PickFolder(lib::tools::Purpose::Gallery))
        )
    });
    assert!(asked, "sent {:?}", harness.state().sent);
}

#[test]
fn dates_are_fixed_from_the_tools_menu() {
    let mut harness = focused_on_a();
    *harness.state_mut().app.library.draft_mut(Field::Taken) = "2001-02-03 04:05".into();
    hover_tool(&mut harness, "Fix dates");
    harness.get_by_label("Set chosen photos").click();
    harness.run();
    let taken = a_meta(&harness).taken.map(|t| t.to_string());
    assert_eq!(taken.as_deref(), Some("2001-02-03 04:05:00"));
}

#[test]
fn keys_leave_the_photos_alone_while_a_menu_is_open_and_escape_closes_it() {
    let mut harness = focused_on_a();
    let (chosen, meta) = (harness.state().app.library.selected.clone(), a_meta(&harness));
    for menu in ["Tools", "Share"] {
        press(&mut harness, menu);
        assert!(harness.ctx.any_popup_open(), "{menu}");
        strike(&mut harness, &[Key::P, Key::Num5, Key::ArrowRight, Key::Escape]);
        assert!(!harness.ctx.any_popup_open(), "{menu}");
        assert_eq!(harness.state().app.library.selected, chosen);
        assert_eq!(a_meta(&harness), meta, "{menu}");
    }
}
