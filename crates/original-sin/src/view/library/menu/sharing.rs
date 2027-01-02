//! The Share menu, the same wherever it opens: what copies are made of and
//! how, what is done with them, and the settings that decide it.

use eframe::egui;
use sin_output::export::Format;
use sin_output::watermark::Corner;

use super::{Menu, settled};
use crate::app::Msg;
use crate::app::library::rights::{self, CopyDetails};
use crate::app::library::{Field, Library, tools};
use crate::view::commands;
use crate::view::library::{field, muted};

const WIDTH: f32 = 280.0;

pub(in crate::view::library) fn show(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.set_max_width(WIDTH);
    ui.label(muted(library.copies_told()).small());
    ui.separator();
    let mut picked = commands::buttons(&commands::SHARING, library, ui);
    ui.separator();
    let own: [Menu; 2] =
        [("Export settings", export_settings), ("Sharing settings", sharing_settings)];
    picked.extend(settled(&own, library, ui));
    picked
}

fn export_settings(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let formats = [
        ("JPEG", Format::Jpeg { quality: 90 }),
        ("AVIF (smaller files, slow to make)", Format::Avif { quality: 80 }),
        ("PNG", Format::Png),
        ("WebP (lossless)", Format::WebP),
        ("TIFF (lossless)", Format::Tiff),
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
    picked.extend(copy_details(library, ui));
    picked
}

/// What copies say about the photo.
fn copy_details(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let hint = "The creator, copyright, caption, tags, stars and date go in each JPEG, PNG, \
                WebP, TIFF and AVIF copy, where other apps and websites read them. Every \
                copy also says how it was made, whatever is chosen here: the photo's file \
                name, its edits and the copy's settings. An original file is copied as it is.";
    ui.label("What copies say about the photo").on_hover_text(hint);
    CopyDetails::ALL
        .into_iter()
        .filter(|&details| ui.radio(library.copy_details == details, details.label()).clicked())
        .map(|details| rights::Msg::CopyDetails(details).into())
        .collect()
}

/// The title of galleries and Drive folders; the rest follows the export
/// settings.
fn sharing_settings(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.label("Title of web galleries and Drive folders (empty names it after what is shown)");
    let picked = field(library, ui, Field::ShareTitle, &library.share_title());
    ui.label(muted(
        "Galleries take their size and watermark from the export settings; uploads also \
            take the format and file names.",
    ));
    picked
}

/// A line of text stamped on every copy, in the corner chosen.
fn watermark(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.label("Watermark (empty for none)");
    let mut picked = field(library, ui, Field::Watermark, "\u{a9} Your Name");
    ui.horizontal_wrapped(|ui| {
        for corner in Corner::ALL {
            if ui.radio(library.corner == corner, corner.name()).clicked() {
                picked.push(tools::Msg::Corner(corner).into());
            }
        }
    });
    picked
}
