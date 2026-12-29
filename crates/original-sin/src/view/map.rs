//! The Map tab: OpenStreetMap tiles with the shown photos clustered on top.
//! Drag to pan, scroll to zoom, click a cluster to see its photos, and
//! right-click to place the chosen photos there.

mod keys;

use eframe::egui::{
    self, Align2, Color32, FontId, Panel, Pos2, Rect, Sense, Stroke, TextEdit, Vec2,
};
use sin_catalog::map::{Cluster, MapView, clusters};
use sin_cloud::tiles::{ATTRIBUTION, OPENSTREETMAP};

use super::library::{bar, muted, steady_menu};
use super::reach;
use super::widgets::cross;
use crate::app::{App, Msg, map};
use crate::gallery::{Gallery, Key as Picture};
use crate::{text, theme};
use sin_cast::NearestFrom;

const CELL: f64 = 56.0;

pub(crate) fn show(app: &App, gallery: &Gallery, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = bar(Panel::top("map-heading"), ui, |ui| heading(app, ui));
    reach::photos(ui);
    let area = ui.available_rect_before_wrap();
    let response = ui.allocate_rect(area, Sense::CLICK | Sense::DRAG);
    let size = (f64::from(area.width()), f64::from(area.height()));
    if !app.map.fitted && app.library.is_open() {
        picked.push(map::Msg::Fit(size).into());
    }
    let view = app.map.view;
    let groups = groups(app, view, size);
    draw(&ui.painter_at(area), gallery, (area, view), &groups);
    picked.extend(gestures(&response, ui, (area, view), &groups));
    picked.extend(place_menu(app, &response, (area, view)));
    picked.extend(keys::pressed(ui, area, &groups));
    picked
}

fn draw(
    painter: &egui::Painter,
    gallery: &Gallery,
    (area, view): (Rect, MapView),
    groups: &[Cluster],
) {
    draw_tiles(painter, gallery, view, area);
    for group in groups {
        draw_cluster(painter, area, group);
    }
    // WHY: the keys and the button above work where the cross is
    cross(painter, (area.center(), 7.0), Stroke::new(1.5, theme::ACCENT));
    painter.text(
        area.right_bottom() - Vec2::new(6.0, 4.0),
        Align2::RIGHT_BOTTOM,
        ATTRIBUTION,
        FontId::proportional(11.0),
        Color32::from_gray(40),
    );
}

const NONE_PLACED: &str = "None of these photos has a place yet. Choose some in the library, then \
                        right-click the map where they were taken.";

/// How many of the shown photos have a place, or what gives them one.
fn placed(app: &App) -> String {
    let shown = app.library.shown.iter().filter_map(|&at| app.library.catalog.get(at));
    let placed = shown.filter(|entry| entry.place().is_some()).count();
    if placed == 0 {
        return NONE_PLACED.to_owned();
    }
    let all = text::photos(app.library.shown.len());
    format!("{} of {all} on the map", text::count(placed))
}

fn heading(app: &App, ui: &mut egui::Ui) -> Vec<Msg> {
    let row = |ui: &mut egui::Ui| {
        let picked = map_buttons(app, ui);
        let words = egui::Label::new(muted(placed(app))).truncate();
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| ui.add(words));
        picked
    };
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), row).inner
}

/// Room for any count, so that the words beside it stay put.
const PLACE: f32 = 210.0;

fn map_buttons(app: &App, ui: &mut egui::Ui) -> Vec<Msg> {
    let source = steady_menu(ui, "Map source", |ui| source(app, ui)).flatten();
    let Vec2 { x, y } = ui.ctx().content_rect().size();
    let fit = ui.button("Fit photos").clicked();
    let fit = fit.then(|| map::Msg::Fit((f64::from(x), f64::from(y))).into());
    source.into_iter().chain(fit).chain(place_button(app, ui)).collect()
}

/// Places the chosen photos where the cross in the middle is.
fn place_button(app: &App, ui: &mut egui::Ui) -> Option<Msg> {
    let chosen = app.library.targets().len();
    let label = format!("Place {} in the middle", text::photos(chosen));
    let place = egui::Button::new(label).min_size(egui::vec2(PLACE, 0.0));
    let place = ui.add_enabled(chosen > 0, place).on_hover_text("Or right-click the map").clicked();
    let MapView { latitude, longitude, .. } = app.map.view;
    place.then(|| map::Msg::PlaceChosen(latitude, longitude).into())
}

/// The address the map's pictures come from, used once it is all typed.
fn source(app: &App, ui: &mut egui::Ui) -> Option<Msg> {
    let id = egui::Id::unique("map-source");
    let kept: Option<String> = ui.data(|data| data.get_temp(id));
    let mut server = kept.unwrap_or_else(|| app.map.server.clone());
    ui.label(muted("Where the map's pictures come from"));
    ui.add(TextEdit::singleline(&mut server).hint_text(OPENSTREETMAP).desired_width(360.0));
    let used = ui.button("Use this").clicked();
    ui.data_mut(|data| data.insert_temp(id, server.clone()));
    if used {
        ui.close();
    }
    used.then(|| map::Msg::Server(server).into())
}

fn screen(area: Rect, x: f64, y: f64) -> Pos2 {
    area.min + Vec2::new(f32::nearest_from(x), f32::nearest_from(y))
}

fn draw_tiles(painter: &egui::Painter, gallery: &Gallery, view: MapView, area: Rect) {
    let size = (f64::from(area.width()), f64::from(area.height()));
    for spot in view.tiles(size) {
        let rect = Rect::from_min_size(
            screen(area, spot.left, spot.top),
            Vec2::splat(f32::nearest_from(spot.size)),
        );
        match gallery.get(&Picture::Tile(spot.key)) {
            Some(texture) => {
                let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
                painter.image(texture.id(), rect, uv, Color32::WHITE);
            }
            None => {
                painter.rect_filled(rect, 0.0, Color32::from_gray(30));
            }
        }
    }
}

fn groups(app: &App, view: MapView, size: (f64, f64)) -> Vec<Cluster> {
    let points: Vec<_> = app
        .library
        .shown
        .iter()
        .filter_map(|&at| Some((at, app.library.catalog.get(at)?.place()?)))
        .collect();
    clusters(&points, &view, size, CELL)
}

fn draw_cluster(painter: &egui::Painter, area: Rect, cluster: &Cluster) {
    let centre = screen(area, cluster.x, cluster.y);
    let count = cluster.members.len();
    let radius = 4.0f32.mul_add(
        f32::nearest_from(f64::from(u32::try_from(count).unwrap_or(u32::MAX)).log10()),
        10.0,
    );
    painter.circle(
        centre,
        radius,
        theme::ACCENT.gamma_multiply(0.85),
        Stroke::new(2.0, Color32::WHITE),
    );
    painter.text(
        centre,
        Align2::CENTER_CENTER,
        count.to_string(),
        FontId::proportional(12.0),
        Color32::WHITE,
    );
}

fn gestures(
    response: &egui::Response,
    ui: &egui::Ui,
    (area, _view): (Rect, MapView),
    groups: &[Cluster],
) -> Vec<Msg> {
    let size = (f64::from(area.width()), f64::from(area.height()));
    let mut picked = Vec::new();
    if response.dragged() {
        let delta = response.drag_delta();
        picked.push(map::Msg::Pan(f64::from(delta.x), f64::from(delta.y)).into());
    }
    let scroll =
        if response.hovered() { ui.input(|input| input.smooth_scroll_delta.y) } else { 0.0 };
    if let Some(pointer) = response.hover_pos().filter(|_| scroll.abs() > 0.5) {
        let anchor = (f64::from(pointer.x - area.min.x), f64::from(pointer.y - area.min.y));
        picked.push(map::Msg::Zoom { steps: f64::from(scroll / 120.0), anchor, size }.into());
    }
    if let Some(click) = response.interact_pointer_pos().filter(|_| response.clicked()) {
        let near = groups.iter().find(|g| screen(area, g.x, g.y).distance(click) < 22.0);
        picked.extend(near.map(|group| map::Msg::Show(group.members.clone()).into()));
    }
    picked
}

/// The menu of a right click, which places the chosen photos where the
/// click fell, wherever the pointer goes from there to the menu.
fn place_menu(app: &App, response: &egui::Response, (area, view): (Rect, MapView)) -> Vec<Msg> {
    let chosen = app.library.targets().len();
    let size = (f64::from(area.width()), f64::from(area.height()));
    let at = |spot: Pos2| {
        view.from_screen((f64::from(spot.x - area.min.x), f64::from(spot.y - area.min.y)), size)
    };
    if let Some(spot) = response.interact_pointer_pos().filter(|_| response.secondary_clicked()) {
        response.ctx.data_mut(|data| data.insert_temp(response.id, at(spot)));
    }
    let clicked = response.ctx.data(|data| data.get_temp::<(f64, f64)>(response.id));
    let target = clicked.unwrap_or_else(|| at(area.center()));
    let mut picked = Vec::new();
    response.context_menu(|ui| {
        let label = format!("Place {chosen} chosen photos here");
        let place = ui.add_enabled(chosen > 0, egui::Button::new(label)).clicked();
        picked.extend(place.then(|| map::Msg::PlaceChosen(target.0, target.1).into()));
    });
    picked
}
