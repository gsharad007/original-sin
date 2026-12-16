//! Faces on screen: the groups of unnamed look-alikes down the left, the
//! bar that names the group on show, and boxes round faces in the viewer
//! and on the group's thumbnails.

use eframe::egui::{
    self, Align2, Button, Color32, FontId, Frame, Margin, Painter, Pos2, Rect, Stroke, StrokeKind,
    TextEdit, Vec2,
};
use sin_catalog::{Area, Develop};

use super::crop;
use crate::app::Msg;
use crate::app::library::{Library, faces};
use crate::theme;
use sin_library::faces::Group;

const UNNAMED: Color32 = Color32::from_rgb(250, 204, 21);
const NAMED: Color32 = Color32::from_rgb(240, 240, 240);

/// The groups of unnamed faces that look alike, each a row to show.
pub(super) fn sidebar(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let groups = &library.faces.groups;
    let Some(header) = super::sidebar::titled("Unnamed faces", groups.len()) else {
        return Vec::new();
    };
    let body = |ui: &mut egui::Ui| {
        let rows = groups.iter().enumerate();
        rows.filter_map(|(at, group)| group_row(library, ui, at, group)).collect::<Vec<Msg>>()
    };
    header.show(ui, body).body_returned.unwrap_or_default()
}

fn group_row(library: &Library, ui: &mut egui::Ui, at: usize, group: &Group) -> Option<Msg> {
    let count = group.faces.len();
    let label = group.guess.as_ref().map_or_else(
        || format!("Person {}   {count}", at + 1),
        |guess| format!("{guess}?   {count}"),
    );
    let row = ui.selectable_label(library.faces.chosen == Some(at), label);
    row.clicked().then(|| faces::Msg::Choose(at).into())
}

/// Above the thumbnails of a group: who they are, with the guess offered.
pub(super) fn banner(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let Some(group) = library.faces.chosen_group() else { return Vec::new() };
    let frame = Frame::new().fill(theme::CARD).inner_margin(Margin::same(8)).corner_radius(6);
    let inner = frame.show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(how_many(group.faces.len()));
            let mut picked = Vec::new();
            if let Some(guess) = &group.guess {
                let yes = ui.button(format!("They are {guess}"));
                picked.extend(yes.clicked().then(|| faces::Msg::Name(guess.clone()).into()));
            }
            picked.extend(name_field(&library.faces.draft, ui));
            picked.extend(not_them(library, ui));
            picked
        })
        .inner
    });
    ui.add_space(6.0);
    inner.inner
}

fn how_many(faces: usize) -> String {
    match faces {
        1 => "One face left in this group.".to_owned(),
        count => format!("{count} faces that look like one person."),
    }
}

/// Taking the chosen photos' faces out of the group, when the model put
/// someone else in it.
pub(super) fn not_them(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    let in_group = library.faces.chosen.is_some_and(|at| !library.chosen_in_group(at).is_empty());
    let hover = "Takes the chosen photos' faces out of this group, so they are not named with \
                    it. They are not put in a group again, and can still be named in the viewer.";
    let button = ui.add_enabled(in_group, Button::new("Not this person")).on_hover_text(hover);
    let button = button.on_disabled_hover_text("Choose the photos of someone else first");
    button.clicked().then(|| faces::Msg::NotThem.into())
}

fn name_field(draft: &str, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut text = draft.to_owned();
    let question = ui.label("Who is this?");
    let field = TextEdit::singleline(&mut text).hint_text("Their name").desired_width(180.0);
    let typed = ui.add(field).labelled_by(question.id);
    let entered = typed.lost_focus() && super::consume_enter(ui);
    let button = ui.add_enabled(!text.trim().is_empty(), Button::new("Name them"));
    let mut picked: Vec<Msg> =
        typed.changed().then(|| faces::Msg::Draft(text.clone()).into()).into_iter().collect();
    if entered || button.clicked() {
        picked.push(faces::Msg::Name(text).into());
    }
    picked
}

/// A picture as drawn: its texture's size, the user's quarter turns, the
/// edits it shows, and where it is on screen.
pub(super) struct Drawn<'a> {
    pub size: Vec2,
    pub turns: u8,
    pub recipe: &'a Develop,
    pub rect: Rect,
}

/// Where a face lands on a drawn picture, if it is still in the crop.
pub(super) fn on_picture(area: Area, drawn: &Drawn<'_>) -> Option<Rect> {
    let [across, down, width, height] = area.fractions();
    let camera = drawn.recipe.camera_shape(f64::from(drawn.size.x), f64::from(drawn.size.y));
    let centre = drawn.recipe.place_point((across, down), camera);
    if !(0.0..=1.0).contains(&centre.0) || !(0.0..=1.0).contains(&centre.1) {
        return None;
    }
    let corners = [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)].map(|(left, up)| {
        let corner = (width.mul_add(left, across), height.mul_add(up, down));
        let placed = drawn.recipe.place_point(corner, camera);
        let (along, below) = crop::turn((fraction(placed.0), fraction(placed.1)), drawn.turns);
        drawn.rect.min + Vec2::new(along * drawn.rect.width(), below * drawn.rect.height())
    });
    Some(Rect::from_points(&corners))
}

#[expect(clippy::cast_possible_truncation, reason = "a fraction of a picture")]
const fn fraction(value: f64) -> f32 {
    value as f32
}

/// Boxes round the faces on the photo in the viewer, named or not. A click
/// on an unnamed face picks it, so the next name typed goes on it.
pub(super) fn outlines(
    library: &Library,
    at: usize,
    drawn: &Drawn<'_>,
    response: &egui::Response,
    ui: &egui::Ui,
) -> Option<Msg> {
    let painter = ui.painter_at(response.rect);
    let hover = response.hover_pos();
    let mut picked = None;
    for (area, name) in library.faces_on(at) {
        let Some(rect) = on_picture(area, drawn) else { continue };
        let chosen = library.faces.picked.is_some_and(|picked| picked == area);
        let over = hover.is_some_and(|p| rect.contains(p));
        outline(&painter, rect, name, (chosen, over));
        let clicked =
            response.clicked() && response.interact_pointer_pos().is_some_and(|p| rect.contains(p));
        if clicked && name.is_none() {
            picked = Some(faces::Msg::Pick((!chosen).then_some(area)).into());
        }
    }
    picked
}

fn outline(painter: &Painter, rect: Rect, name: Option<&str>, (chosen, over): (bool, bool)) {
    let color = if name.is_some() { NAMED } else { UNNAMED };
    let width = if chosen || over { 3.0 } else { 1.5 };
    painter.rect_stroke(rect, 4.0, Stroke::new(width, color), StrokeKind::Outside);
    let label = match (name, chosen) {
        (Some(name), _) => Some(name.to_owned()),
        (None, true) => Some("Type their name under People".to_owned()),
        (None, false) => over.then(|| "Click to name".to_owned()),
    };
    if let Some(label) = label {
        tag(painter, Pos2::new(rect.center().x, rect.bottom() + 4.0), &label, color);
    }
}

fn tag(painter: &Painter, at: Pos2, text: &str, color: Color32) {
    let font = FontId::proportional(13.0);
    let galley = painter.layout_no_wrap(text.to_owned(), font, Color32::BLACK);
    let rect = Align2::CENTER_TOP.anchor_size(at, galley.size()).expand(3.0);
    painter.rect_filled(rect, 3.0, color);
    painter.galley(rect.min + Vec2::splat(3.0), galley, Color32::BLACK);
}

/// On a thumbnail of the group on show, a box round the face that put the
/// photo in the group.
pub(super) fn mark_grouped(
    library: &Library,
    path: &std::path::Path,
    drawn: &Drawn<'_>,
    painter: &Painter,
) {
    let Some(group) = library.faces.chosen_group() else { return };
    let areas = group.faces.iter().filter(|(photo, _)| photo == path);
    for rect in areas.filter_map(|&(_, area)| on_picture(area, drawn)) {
        painter.rect_stroke(rect, 2.0, Stroke::new(2.0, UNNAMED), StrokeKind::Outside);
    }
}

#[cfg(test)]
mod tests {
    use sin_catalog::develop::Crop;

    use super::*;

    fn drawn(recipe: &Develop, turns: u8) -> Drawn<'_> {
        let rect = Rect::from_min_size(Pos2::new(10.0, 20.0), Vec2::new(200.0, 100.0));
        Drawn { size: Vec2::new(200.0, 100.0), turns, recipe, rect }
    }

    fn close(a: Rect, b: Rect) -> bool {
        (a.min - b.min).length() < 0.01 && (a.max - b.max).length() < 0.01
    }

    #[test]
    fn faces_follow_the_crop_and_the_turns() {
        let area = Area { x: 2500, y: 5000, w: 1000, h: 2000 };
        let plain = Develop::default();
        let want = Rect::from_min_max(Pos2::new(50.0, 60.0), Pos2::new(70.0, 80.0));
        assert!(close(on_picture(area, &drawn(&plain, 0)).expect("shown"), want));
        let cropped = Develop { crop: Crop::new(0.0, 0.0, 0.5, 1.0), ..Develop::default() };
        let want = Rect::from_min_max(Pos2::new(90.0, 60.0), Pos2::new(130.0, 80.0));
        assert!(close(on_picture(area, &drawn(&cropped, 0)).expect("shown"), want));
        let gone = Area { x: 7500, ..area };
        assert!(on_picture(gone, &drawn(&cropped, 0)).is_none());
        let turned = on_picture(area, &drawn(&plain, 1)).expect("shown");
        assert!((turned.center() - Pos2::new(110.0, 45.0)).length() < 0.01, "{turned:?}");
    }
}
