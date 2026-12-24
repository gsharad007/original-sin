//! What keeps everything in its place: rows, tabs and slots whose size
//! never depends on what is in them.

use eframe::egui::{
    self, Align, Align2, Label, Layout, Rect, RichText, ScrollArea, Sense, TextStyle, TextWrapMode,
    UiBuilder, WidgetText, vec2,
};

use eframe::egui::scroll_area::ScrollBarVisibility;
use eframe::egui::style::ScrollStyle;

use crate::view::reach;
use crate::{text, theme};

/// The height of every row, and of the bars above and below the photos.
pub(crate) const ROW: f32 = 20.0;
pub(crate) const BAR: f32 = 24.0;
/// The widths of the panels at the sides.
pub(crate) const LEFT: f32 = 196.0;
pub(crate) const RIGHT: f32 = 264.0;

/// One row of a list: its name, cut short if it must be, and at the right
/// end how many photos it holds; dim when it holds none.
pub(super) fn row(
    ui: &mut egui::Ui,
    chosen: bool,
    (name, indent, count): (&str, f32, Option<usize>),
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::click());
    reach::follow(ui);
    let counted = count.map(text::count);
    let label = counted.as_ref().map_or_else(|| name.to_owned(), |n| format!("{name}   {n}"));
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, true, chosen, label.as_str())
    });
    let visuals = ui.style().interact_selectable(&response, chosen);
    if chosen || response.hovered() {
        ui.painter().rect_filled(rect, 4.0, visuals.weak_bg_fill);
    }
    let colour = if count == Some(0) && !chosen { theme::FAINT } else { visuals.text_color() };
    let inside = Rect::from_min_max(rect.min + vec2(6.0 + indent, 0.0), rect.max - vec2(6.0, 0.0));
    let taken = counted.map_or(0.0, |count| right_text(&count, inside, colour, ui));
    let width = (inside.width() - taken).max(0.0);
    let name = WidgetText::from(name);
    let name = name.into_galley(ui, Some(TextWrapMode::Truncate), width, TextStyle::Button);
    let at = Align2::LEFT_CENTER.align_size_within_rect(name.size(), inside).min;
    ui.painter().galley(at, name, colour);
    response
}

/// Writes at the right end, and says how much of the width that took.
fn right_text(words: &str, inside: Rect, colour: egui::Color32, ui: &egui::Ui) -> f32 {
    let font = TextStyle::Small.resolve(ui.style());
    let at = inside.right_center();
    ui.painter().text(at, Align2::RIGHT_CENTER, words, font, colour).width() + 6.0
}

/// Tabs in columns of one width, those with nothing in them dim; the one
/// clicked.
pub(super) fn tabs<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    columns: usize,
    tabs: impl IntoIterator<Item = (T, &'static str, bool)>,
    current: T,
) -> Option<T> {
    let tabs: Vec<_> = tabs.into_iter().collect();
    let mut clicked = None;
    ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
    ui.spacing_mut().button_padding.x = 4.0;
    for line in tabs.chunks(columns) {
        ui.columns(columns, |cells| {
            let row = cells.iter_mut().zip(line);
            clicked = row.fold(clicked, |clicked, (cell, &(tab, name, filled))| {
                self::tab(cell, tab == current, (name, filled)).then_some(tab).or(clicked)
            });
        });
    }
    clicked
}

fn tab(ui: &mut egui::Ui, current: bool, (name, filled): (&str, bool)) -> bool {
    let words = RichText::new(name).small();
    let words = if filled || current { words } else { words.color(theme::FAINT) };
    let button = egui::Button::selectable(current, words).min_size(vec2(ui.available_width(), ROW));
    ui.add(button).clicked()
}

/// A space of one height whatever is in it, which scrolls when more is.
pub(crate) fn slot<R>(
    ui: &mut egui::Ui,
    (name, height): (&str, f32),
    body: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    reach::late(ui, rect);
    let mut inside = ui.new_child(UiBuilder::new().id_salt(name).max_rect(rect));
    // WHY: a bar over the words, so that their width does not turn on how many there are
    inside.spacing_mut().scroll = ScrollStyle::thin();
    inside.spacing_mut().scroll.floating_allocated_width = 0.0;
    let area = ScrollArea::vertical().id_salt(name).auto_shrink(false);
    let followed = |ui: &mut egui::Ui| {
        let shown = body(ui);
        reach::follow(ui);
        shown
    };
    area.show(&mut inside, followed).inner
}

/// A scrolling space whose bar always has its room.
pub(crate) fn pane(name: &str) -> ScrollArea {
    let shown = ScrollBarVisibility::AlwaysVisible;
    ScrollArea::vertical().id_salt(name).auto_shrink(false).scroll_bar_visibility(shown)
}

/// All the room there is, of which nothing inside takes more.
pub(crate) fn within<R>(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let (rect, _) = ui.allocate_exact_size(ui.available_size(), Sense::hover());
    body(&mut ui.new_child(UiBuilder::new().max_rect(rect)))
}

/// A place of one width in a row, whatever is in it.
pub(crate) fn cell<R>(ui: &mut egui::Ui, width: f32, body: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let (rect, _) = ui.allocate_exact_size(vec2(width, ROW), Sense::hover());
    let layout = Layout::left_to_right(Align::Center);
    body(&mut ui.new_child(UiBuilder::new().max_rect(rect).layout(layout)))
}

/// Text on one line of a set width, cut short if it must be, and whole
/// under the pointer.
pub(crate) fn line(ui: &mut egui::Ui, width: f32, words: impl Into<WidgetText>) {
    cell(ui, width, |ui| ui.add(Label::new(words).truncate()));
}

/// A cross that does what its name says; whether it was clicked.
pub(crate) fn cross(ui: &mut egui::Ui, there: bool, name: &str) -> bool {
    let cross = ui.add_enabled(there, egui::Button::new("\u{2716}").small()).on_hover_text(name);
    cross.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, there, name));
    cross.clicked()
}
