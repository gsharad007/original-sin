//! The photo context menu and the Tools menu.

use eframe::egui::{self, Button};
use sin_catalog::develop::{Adjust, Develop, Finish};
use sin_catalog::{Edit, Flag, Rating, Rotation};
use sin_library::export::Format;
use sin_library::watermark::Corner;

use super::{field, retouch};
use crate::app::Msg;
use crate::app::library::retouch::Msg as Retouch;
use crate::app::library::{
    Field, Library, THUMB_LIMITS, Tool, collage, edit, faces, load, organise, print, things, tools,
};
use crate::text;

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
    ui.menu_button("Edits", |ui| picked.extend(edits(library, ui)));
    ui.separator();
    picked.extend(files(ui));
    picked.into_iter().flatten().collect()
}

/// Opening, showing, moving, renaming and binning the file.
fn files(ui: &mut egui::Ui) -> [Option<Msg>; 5] {
    let open = item(ui, "Open in default app", tools::Msg::Run(Tool::OpenFile));
    let show = item(ui, "Show in folder", tools::Msg::Run(Tool::ShowInFolder));
    ui.separator();
    [
        open,
        show,
        item(ui, "Move to folder…", organise::Msg::Move),
        item(ui, "Rename… (F2)", organise::Msg::Rename),
        item(ui, "Move to trash… (Del)", organise::Msg::Trash),
    ]
}

/// Picasa's one-click fixes for every chosen photo, and moving edits from
/// one photo to others.
fn edits(library: &Library, ui: &mut egui::Ui) -> Vec<Option<Msg>> {
    let mut picked = Vec::new();
    if let Some(at) = library.current().filter(|_| ui.button("Edit in viewer (E)").clicked()) {
        picked.extend(retouch::open_editor(at).map(Some));
    }
    picked.extend([
        fix(ui, "✨ I'm feeling lucky", Adjust::Lucky),
        fix(ui, "Auto contrast", Adjust::AutoContrast(true)),
        fix(ui, "Auto colour", Adjust::AutoColour(true)),
        fix(ui, "Black & white", Adjust::Finish(Finish::BlackWhite)),
        fix(ui, "Sepia", Adjust::Finish(Finish::Sepia)),
        fix(ui, "Sharpen", Adjust::Sharpen(40)),
    ]);
    ui.separator();
    picked.extend(moving(library, ui));
    picked
}

fn fix(ui: &mut egui::Ui, label: &str, change: Adjust) -> Option<Msg> {
    item(ui, label, Retouch::Adjust(change))
}

/// Copying edits from one photo, pasting them on others, or dropping them.
fn moving(library: &Library, ui: &mut egui::Ui) -> [Option<Msg>; 3] {
    let copy = item(ui, "Copy edits", Retouch::Copy);
    let paste = ui.add_enabled(library.retouch.copied.is_some(), Button::new("Paste edits"));
    let paste = paste.clicked().then(|| Retouch::Paste.into());
    [copy, paste, fix(ui, "Reset edits", Adjust::All(Develop::default()))]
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
        item(ui, "Print… (Ctrl+P)", print::Msg::Open),
        item(ui, "Make a collage…", collage::Msg::Open),
        item(ui, "Contact sheet…", tools::Msg::Run(Tool::ContactSheet)),
        item(ui, "Geotag from a GPX track…", tools::Msg::Run(Tool::Geotag)),
        item(ui, "Find copies and look-alikes", tools::Msg::Run(Tool::LookAlikes)),
        item(ui, "Name places (GeoNames)", tools::Msg::Run(Tool::NamePlaces)),
        find_faces(ui),
        find_things(ui),
        item(ui, "Import Picasa stars, tags and albums", tools::Msg::Run(Tool::Picasa)),
        item(ui, "Reload library", load::Msg::Reload),
    ];
    ui.separator();
    ui.menu_button("Export settings", |ui| {
        picked.extend(export_settings(library, ui).into_iter().map(Some));
    });
    ui.menu_button("Fix dates", |ui| picked.extend(dates(library, ui).into_iter().map(Some)));
    ui.menu_button("Thumbnail cache", |ui| picked.extend(cache(library, ui).into_iter().map(Some)));
    picked.into_iter().flatten().collect()
}

/// How much the thumbnail cache holds, and the most it may.
fn cache(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    if let Some(usage) = library.thumb_usage {
        let held = text::human_bytes(usage.bytes);
        ui.label(format!("Holds {held} in {} thumbnails", text::count(usage.files)));
    }
    THUMB_LIMITS
        .into_iter()
        .filter_map(|limit| {
            let chosen = ui.radio(library.thumb_limit == limit, format!("At most {}", size(limit)));
            chosen.clicked().then(|| load::Msg::CacheLimit(limit).into())
        })
        .collect()
}

/// A limit in whole megabytes or gigabytes.
fn size(bytes: u64) -> String {
    if bytes >= 1 << 30 { format!("{} GB", bytes >> 30) } else { format!("{} MB", bytes >> 20) }
}

/// Naming what photos show, with what it fetches the first time.
fn find_things(ui: &mut egui::Ui) -> Option<Msg> {
    let hover = format!(
        "Looks at every photo and names what it shows (dog, beach, church, pizza…), \
         so you can search for it and browse it under Things. The first time, it \
         downloads a {} MB model from GitHub. Your photos never leave this computer.",
        sin_cloud::models::THINGS_MODEL_MEGABYTES
    );
    let button = ui.button("Find what photos show").on_hover_text(hover);
    button.clicked().then(|| things::Msg::Find.into())
}

/// Finding faces, with what it fetches the first time.
fn find_faces(ui: &mut egui::Ui) -> Option<Msg> {
    let hover = format!(
        "Finds faces in every photo and gathers look-alikes under Unnamed faces. \
         The first time, it downloads a {} MB face model from GitHub. \
         Your photos never leave this computer.",
        sin_cloud::models::FACE_MODEL_MEGABYTES
    );
    let button = ui.button("Find and group faces").on_hover_text(hover);
    button.clicked().then(|| faces::Msg::Find.into())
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
        ("Original file (no edits)", Format::Original),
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
    picked.extend(watermark(library, ui));
    picked
}

/// A line of text stamped on every copy, in the corner chosen.
fn watermark(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.label("Watermark (empty for none)");
    let mut picked = field(library, ui, Field::Watermark, "© Your Name");
    ui.horizontal_wrapped(|ui| {
        for corner in Corner::ALL {
            if ui.radio(library.corner == corner, corner.name()).clicked() {
                picked.push(tools::Msg::Corner(corner).into());
            }
        }
    });
    picked
}
