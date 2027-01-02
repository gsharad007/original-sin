//! Placing photos on the map with a right click.

use super::*;

#[test]
fn photos_are_placed_where_the_click_fell_not_under_the_menu() {
    let mut app = idle_app();
    app.tab = Tab::Map;
    let mut harness = harness(app);
    harness.run();
    harness.state_mut().app.map.view.zoom = 3.0;
    harness.run();
    let spot = egui::pos2(500.0, 400.0);
    harness.hover_at(spot);
    harness.run();
    for pressed in [true, false] {
        let (button, modifiers) = (egui::PointerButton::Secondary, Modifiers::NONE);
        harness.event(egui::Event::PointerButton { pos: spot, button, pressed, modifiers });
        harness.run();
    }
    let item = harness.get_by_label_contains("chosen photos here").rect().center();
    assert!(item.distance(spot) > 20.0);
    harness.get_by_label_contains("chosen photos here").click();
    harness.run();
    let library = &harness.state().app.library;
    let placed = library.current().and_then(|at| library.catalog.get(at)?.place()).expect("placed");
    let view = harness.state().app.map.view;
    let area = harness.ctx.content_rect();
    let size = (f64::from(area.width()), f64::from(area.height()));
    let away = |x: f32| view.from_screen((f64::from(x), 0.0), size).1;
    let (at_spot, at_item) = (away(spot.x), away(item.x));
    let off = |longitude: f64| (placed.longitude() - longitude).abs();
    assert!(off(at_spot) < off(at_item) / 4.0, "{placed:?} for {at_spot} not {at_item}");
}
