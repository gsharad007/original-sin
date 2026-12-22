use std::path::{Path, PathBuf};

use eframe::egui::{self, RichText};
use sin_core::Layout;
use sin_engine::Thoroughness;

use super::widgets::{card, muted, primary};
use crate::model::{Msg, Setup, Side};
use crate::text;
use crate::theme;

/// Choosing where photos come from; the library too, until there is one.
pub(super) fn show(setup: &Setup, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut messages = Vec::new();
    if let Some(library) = &setup.library {
        messages.extend(folder_card(ui, Side::Takeout, setup.takeout.as_deref()));
        messages.extend(destination(library, ui));
    } else {
        ui.columns_const(|[left, right]| {
            messages.extend(folder_card(left, Side::Library, None));
            messages.extend(folder_card(right, Side::Takeout, setup.takeout.as_deref()));
        });
    }
    egui::CollapsingHeader::new("Options").show(ui, |ui| messages.extend(options(setup, ui)));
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

fn folder_card(ui: &mut egui::Ui, side: Side, chosen: Option<&Path>) -> Vec<Msg> {
    let (title, hint) = match side {
        Side::Library => (text::LIBRARY_TITLE, text::LIBRARY_HINT),
        Side::Takeout => (text::TAKEOUT_TITLE, text::TAKEOUT_HINT),
    };
    let hovering = ui.input(|input| !input.raw.hovered_files.is_empty());
    let response = card(ui, hovering.then_some(theme::ACCENT), |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(RichText::new(title).heading());
        ui.label(muted(hint));
        if let Some(path) = chosen {
            ui.label(RichText::new(path.display().to_string()).monospace());
        }
        browse_buttons(ui, side)
    });
    let dropped = dropped_onto(ui, response.response.rect).map(|path| Msg::Picked(side, path));
    response.inner.into_iter().chain(dropped).collect()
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

fn dropped_onto(ui: &egui::Ui, area: egui::Rect) -> Option<PathBuf> {
    ui.input(|input| {
        let inside = input.pointer.hover_pos().is_some_and(|pos| area.contains(pos));
        let file = input.raw.dropped_files.first()?.path().to_path_buf();
        inside.then(|| folder_of_drop(file))
    })
}

fn folder_of_drop(path: PathBuf) -> PathBuf {
    let is_zip = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("zip"));
    match (path.extension(), path.parent()) {
        (Some(_), Some(parent)) if !is_zip => parent.to_path_buf(),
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
    messages
}

fn footer(setup: &Setup, ui: &mut egui::Ui) -> Option<Msg> {
    let problem =
        setup.problem.clone().or_else(|| setup.overlaps().then(|| text::OVERLAP.to_owned()));
    if let Some(problem) = problem {
        ui.label(RichText::new(format!("Problem: {problem}")).color(theme::DANGER));
    }
    setup.takeout.as_ref()?;
    let ready = setup.request().is_some();
    primary(ui, text::SCAN, ready).clicked().then_some(Msg::StartScan)
}
