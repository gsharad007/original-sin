//! The photo context menu and the Tools menu.

use eframe::egui;
use sin_catalog::{Edit, Flag, Rating, Rotation};
use sin_library::export::Format;

use super::field;
use crate::app::Msg;
use crate::app::library::{Field, Library, Tool, edit, load, tools};

fn item(ui: &mut egui::Ui, label: &str, msg: impl Into<Msg>) -> Option<Msg> {
    ui.button(label).clicked().then(|| msg.into())
}

fn apply(ui: &mut egui::Ui, label: &str, change: Edit) -> Option<Msg> {
    item(ui, label, edit::Msg::Apply(change))
}

/// What a right-click on a photo offers.
pub(super) fn photo(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let favorite =
        library.current().and_then(|at| library.catalog.get(at)).is_some_and(|e| e.meta.favorite);
    let mut picked = vec![
        apply(
            ui,
            if favorite { "Unfavourite (F)" } else { "Favourite (F)" },
            Edit::Favorite(!favorite),
        ),
        apply(ui, "Pick (P)", Edit::Flag(Flag::Picked)),
        apply(ui, "Reject (X)", Edit::Flag(Flag::Rejected)),
        apply(ui, "Unflag (U)", Edit::Flag(Flag::Unflagged)),
        apply(ui, "Turn right (R)", Edit::Rotate(Rotation::quarter_turns(1))),
        apply(ui, "Turn left (L)", Edit::Rotate(Rotation::quarter_turns(3))),
    ];
    ui.menu_button("Rating", |ui| picked.extend(ratings(ui)));
    ui.separator();
    picked.push(item(ui, "Open in default app", tools::Msg::Run(Tool::OpenFile)));
    picked.push(item(ui, "Show in folder", tools::Msg::Run(Tool::ShowInFolder)));
    picked.into_iter().flatten().collect()
}

fn ratings(ui: &mut egui::Ui) -> Vec<Option<Msg>> {
    (0..=Rating::MAX)
        .map(|stars| {
            let label = if stars == 0 {
                "No stars (0)".to_owned()
            } else {
                format!("{} ({stars})", "★".repeat(usize::from(stars)))
            };
            Rating::new(stars).and_then(|rating| apply(ui, &label, Edit::Rate(rating)))
        })
        .collect()
}

/// The batch tools, with their few settings.
pub(super) fn tools(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = vec![
        item(ui, "Export copies…", tools::Msg::Run(Tool::Export)),
        item(ui, "Contact sheet…", tools::Msg::Run(Tool::ContactSheet)),
        item(ui, "Geotag from a GPX track…", tools::Msg::Run(Tool::Geotag)),
        item(ui, "Find copies and look-alikes", tools::Msg::Run(Tool::LookAlikes)),
        item(ui, "Name places (GeoNames)", tools::Msg::Run(Tool::NamePlaces)),
        item(ui, "Import Picasa stars, tags and albums", tools::Msg::Run(Tool::Picasa)),
        item(ui, "Reload library", load::Msg::Reload),
    ];
    ui.separator();
    ui.menu_button("Export settings", |ui| {
        picked.extend(export_settings(library, ui).into_iter().map(Some));
    });
    ui.menu_button("Fix dates", |ui| picked.extend(dates(library, ui).into_iter().map(Some)));
    picked.into_iter().flatten().collect()
}

/// Picasa's "Adjust date and time": shift or set the chosen photos' times.
/// The corrected time goes in the sidecar; the file keeps its own.
fn dates(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.label("Move the times by, e.g. +2h or -1d 30m");
    let mut picked = field(library, ui, Field::Shift, "+1h");
    picked.extend(item(ui, "Shift chosen photos", edit::Msg::Commit(Field::Shift)));
    ui.separator();
    ui.label("Or set them to");
    picked.extend(field(library, ui, Field::Taken, "2024-03-01 10:00"));
    picked.extend(item(ui, "Set chosen photos", edit::Msg::Commit(Field::Taken)));
    ui.separator();
    picked.extend(apply(ui, "Back to the camera's times", Edit::Taken(None)));
    picked
}

fn export_settings(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let formats = [
        ("JPEG", Format::Jpeg { quality: 90 }),
        ("PNG", Format::Png),
        ("Original file", Format::Original),
    ];
    let mut picked: Vec<Msg> = formats
        .into_iter()
        .filter(|(label, format)| ui.radio(library.format == *format, *label).clicked())
        .map(|(_, format)| tools::Msg::Format(format).into())
        .collect();
    ui.label("Longest side in pixels (empty keeps the size)");
    picked.extend(field(library, ui, Field::Side, "2048"));
    ui.label("File names: {name} {date} {time} {seq} {camera} {rating}");
    picked.extend(field(library, ui, Field::Template, "{date}-{seq}"));
    picked
}
