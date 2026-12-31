use std::path::{Path, PathBuf};

use eframe::egui::{self, Checkbox, RichText};
use sin_core::Layout;
use sin_engine::Thoroughness;

use super::library::fixed::line;
use super::widgets::{card, muted, primary};
use crate::model::{Msg, Setup, Side};
use crate::text;
use crate::theme;

/// What bringing every zip is good for.
const WHOLE: &str = "Google may put a photo in one zip and its date, album or place in another. \
    All of them are read as one, unless the library is beside them.";
/// When reading everything again is good.
const AGAIN: &str = "Files that have the size and time they had before are taken as they were. \
    This reads each one afresh, which is slower.";

/// Choosing where photos come from; the library too, until there is one.
/// Choosing a source starts comparing it, so once there is a library, what
/// that goes by stands above it.
pub(super) fn show(setup: &Setup, ui: &mut egui::Ui) -> Vec<Msg> {
    let (mut messages, mut over) = (Vec::new(), None);
    let mut card = |ui: &mut egui::Ui, side, chosen| {
        let (picked, area) = folder_card(ui, side, chosen);
        over = over.or_else(|| is_over(ui, area).then_some(side));
        picked
    };
    if let Some(library) = &setup.library {
        messages.extend(destination(library, ui));
        messages.extend(options(setup, ui));
        messages.extend(card(ui, Side::Takeout, setup.takeout.as_deref()));
    } else {
        ui.columns_const(|[left, right]| {
            messages.extend(card(left, Side::Library, None));
            messages.extend(card(right, Side::Takeout, setup.takeout.as_deref()));
        });
        messages.extend(options(setup, ui));
    }
    messages.extend(dropped(ui, over, setup.library.is_some()));
    messages.extend(footer(setup, ui));
    messages
}

/// Which library the photos go into, and a way to choose another.
fn destination(library: &Path, ui: &mut egui::Ui) -> Option<Msg> {
    ui.horizontal(|ui| {
        ui.label(muted("Into"));
        ui.label(library.display().to_string());
        ui.button("Change\u{2026}").clicked().then_some(Msg::Browse(Side::Library))
    })
    .inner
}

/// A card to choose a folder on, and where it is.
fn folder_card(ui: &mut egui::Ui, side: Side, chosen: Option<&Path>) -> (Vec<Msg>, egui::Rect) {
    let (title, hint) = match side {
        Side::Library => (text::LIBRARY_TITLE, text::LIBRARY_HINT),
        Side::Takeout => (text::TAKEOUT_TITLE, text::TAKEOUT_HINT),
    };
    let hovering = ui.input(|input| !input.raw.hovered_files.is_empty());
    let response = card(ui, hovering.then_some(theme::ACCENT), |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(RichText::new(title).heading());
        ui.label(muted(hint));
        let path = chosen.map_or_else(|| "None chosen yet".into(), Path::to_string_lossy);
        let path = RichText::new(path).monospace();
        line(ui, ui.available_width(), if chosen.is_some() { path } else { path.weak() });
        browse_buttons(ui, side)
    });
    (response.inner, response.response.rect)
}

fn browse_buttons(ui: &mut egui::Ui, side: Side) -> Vec<Msg> {
    ui.horizontal(|ui| {
        let folder = ui.button(text::BROWSE).clicked().then_some(Msg::Browse(side));
        let zip = (side == Side::Takeout && ui.button(text::BROWSE_ZIP).clicked())
            .then_some(Msg::BrowseZip);
        ui.label(muted(text::DROP_HERE));
        folder.into_iter().chain(zip).collect()
    })
    .inner
}

fn is_over(ui: &egui::Ui, area: egui::Rect) -> bool {
    ui.input(|input| input.pointer.hover_pos().is_some_and(|pos| area.contains(pos)))
}

/// What a file dropped anywhere on the page is chosen as. Few systems say
/// where the pointer is while something is dragged from another program, so
/// one over no card is what is still to be chosen: photos to import once
/// there is a library. A zip is never a library.
fn dropped(ui: &egui::Ui, over: Option<Side>, has_library: bool) -> Option<Msg> {
    let file = ui.input(|input| Some(input.raw.dropped_files.first()?.path().to_path_buf()))?;
    let next = if has_library { Side::Takeout } else { Side::Library };
    let side = if is_zip(&file) { Side::Takeout } else { over.unwrap_or(next) };
    Some(Msg::Picked(side, folder_of_drop(file)))
}

fn is_zip(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"))
}

fn folder_of_drop(path: PathBuf) -> PathBuf {
    match (path.extension(), path.parent()) {
        (Some(_), Some(parent)) if !is_zip(&path) && !path.is_dir() => parent.to_path_buf(),
        _ => path,
    }
}

fn options(setup: &Setup, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut messages = Vec::new();
    ui.label(muted("New photos go into folders named"));
    ui.horizontal(|ui| {
        for layout in Layout::ALL {
            let picked = ui.selectable_label(setup.layout == layout, text::layout_name(layout));
            messages.extend(picked.clicked().then_some(Msg::ChooseLayout(layout)));
        }
    });
    ui.label(muted("Photos you already have are told by"));
    ui.horizontal(|ui| {
        for depth in [Thoroughness::Quick, Thoroughness::Deep] {
            let picked = ui.selectable_label(setup.depth == depth, text::depth_name(depth));
            messages.extend(picked.clicked().then_some(Msg::ChooseDepth(depth)));
        }
    });
    messages.extend(sweep(setup, ui));
    messages
}

/// How much is read: every zip of an export, and files known already.
fn sweep(setup: &Setup, ui: &mut egui::Ui) -> Vec<Msg> {
    let is_split = setup.parts.zips.len() > 1;
    let (mut whole, mut again) = (setup.whole, setup.again);
    ui.horizontal(|ui| {
        let whole_box = Checkbox::new(&mut whole, "All zips of the export together");
        let is_whole_told = ui.add_enabled(is_split, whole_box).on_hover_text(WHOLE).changed();
        let is_again_told = ui.checkbox(&mut again, "Read every file again").on_hover_text(AGAIN);
        let bring = is_whole_told.then_some(Msg::BringWhole(whole));
        let read = is_again_told.changed().then_some(Msg::ReadAgain(again));
        bring.into_iter().chain(read).collect()
    })
    .inner
}

fn footer(setup: &Setup, ui: &mut egui::Ui) -> Option<Msg> {
    let ready = setup.request().is_some();
    let scan = primary(ui, text::SCAN, ready).clicked().then_some(Msg::StartScan);
    line(ui, ui.available_width(), remark(setup));
    scan
}

/// What is wrong with what was chosen, or else that more could be.
fn remark(setup: &Setup) -> RichText {
    let overlap = || setup.overlaps().then(|| text::OVERLAP.to_owned());
    let problem = setup.problem.clone().or_else(overlap);
    let problem = problem.map(|why| RichText::new(format!("Problem: {why}")).color(theme::DANGER));
    let part = || {
        (setup.parts.zips.len() > 1).then(|| muted(text::parts(&setup.parts, setup.is_together())))
    };
    problem.or_else(part).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dropped_folder_with_a_dot_in_its_name_is_itself() {
        let home = tempfile::tempdir().expect("temp");
        let dotted = home.path().join("ann.b");
        std::fs::create_dir(&dotted).expect("made");
        assert_eq!(folder_of_drop(dotted.clone()), dotted);
        assert_eq!(folder_of_drop(home.path().join("a.jpg")), home.path());
    }
}
