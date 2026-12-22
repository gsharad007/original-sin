//! The Map tab: OpenStreetMap tiles with the shown photos clustered on top.
//! Drag to pan, scroll to zoom, click a cluster to see its photos, and
//! right-click to place the chosen photos there.

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, TextEdit, Vec2};
use sin_catalog::map::{Cluster, MapView, clusters};
use sin_cloud::tiles::ATTRIBUTION;

use super::library::muted;
use crate::app::{App, Msg, map};
use crate::gallery::{Gallery, Key};
use crate::theme;
use sin_cast::NearestFrom;

const CELL: f64 = 56.0;

pub(crate) fn show(app: &App, gallery: &Gallery, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = bar(app, ui);
    let area = ui.available_rect_before_wrap();
    let response = ui.allocate_rect(area, Sense::click_and_drag());
    let size = (f64::from(area.width()), f64::from(area.height()));
    if !app.map.fitted && app.library.is_open() {
        picked.push(map::Msg::Fit(size).into());
    }
    let view = app.map.view;
    let groups = groups(app, view, size);
    draw(&ui.painter_at(area), gallery, (area, view), &groups);
    picked.extend(gestures(&response, ui, (area, view), &groups));
    picked.extend(place_menu(app, &response, (area, view)));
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
    painter.text(
        area.right_bottom() - Vec2::new(6.0, 4.0),
        Align2::RIGHT_BOTTOM,
        ATTRIBUTION,
        FontId::proportional(11.0),
        Color32::from_gray(40),
    );
}

fn placed(app: &App) -> String {
    let placed = app
        .library
        .shown
        .iter()
        .filter_map(|&at| app.library.catalog.get(at))
        .filter(|e| e.place().is_some())
        .count();
    format!("{placed} of the {} shown photos have a place", app.library.shown.len())
}

fn bar(app: &App, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.horizontal(|ui| {
        ui.label(muted(placed(app)));
        let width = (ui.available_width() - 120.0).max(120.0);
        let mut server = app.map.server.clone();
        let typed = ui.add(
            TextEdit::singleline(&mut server)
                .hint_text(sin_cloud::tiles::OPENSTREETMAP)
                .desired_width(width),
        );
        let mut picked: Vec<Msg> =
            typed.lost_focus().then(|| map::Msg::Server(server).into()).into_iter().collect();
        let size = ui.ctx().content_rect().size();
        picked.extend(
            ui.button("Fit photos")
                .clicked()
                .then(|| map::Msg::Fit((f64::from(size.x), f64::from(size.y))).into()),
        );
        picked
    })
    .inner
}

fn screen(area: Rect, x: f64, y: f64) -> Pos2 {
    area.min + Vec2::new(narrow(x), narrow(y))
}

fn narrow(value: f64) -> f32 {
    f32::nearest_from(value)
}

fn draw_tiles(painter: &egui::Painter, gallery: &Gallery, view: MapView, area: Rect) {
    let size = (f64::from(area.width()), f64::from(area.height()));
    for spot in view.tiles(size) {
        let rect =
            Rect::from_min_size(screen(area, spot.left, spot.top), Vec2::splat(narrow(spot.size)));
        match gallery.get(&Key::Tile(spot.key)) {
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
    let radius =
        4.0f32.mul_add(narrow(f64::from(u32::try_from(count).unwrap_or(u32::MAX)).log10()), 10.0);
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
