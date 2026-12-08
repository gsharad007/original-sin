use std::path::{Path, PathBuf};

use eframe::egui::{self, RichText};
use sin_core::Layout;
use sin_engine::Thoroughness;

use super::widgets::{card, muted, primary};
use crate::model::{Msg, Setup, Side};
use crate::text;
use crate::theme;

pub(super) fn show(setup: &Setup, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut messages = Vec::new();
    ui.label(muted(text::TAGLINE));
    ui.add_space(8.0);
    ui.columns(2, |columns| {
        messages.extend(folder_card(&mut columns[0], Side::Library, setup.library.as_deref()));
        messages.extend(folder_card(&mut columns[1], Side::Takeout, setup.takeout.as_deref()));
    });
    messages.extend(options(setup, ui));
    messages.extend(footer(setup, ui));
    messages
}

fn folder_card(ui: &mut egui::Ui, side: Side, chosen: Option<&Path>) -> Vec<Msg> {
    let (title, hint) = match side {
        Side::Library => (text::LIBRARY_TITLE, text::LIBRARY_HINT),
        Side::Takeout => (text::TAKEOUT_TITLE, text::TAKEOUT_HINT),
    };
    let hovering = ui.input(|input| !input.raw.hovered_files.is_empty());
    let response = card(ui, hovering.then_some(theme::ACCENT), |ui| {
        ui.set_min_height(170.0);
        ui.label(RichText::new(title).heading());
        ui.label(muted(hint));
        let shown =
            chosen.map_or_else(|| text::DROP_HERE.to_owned(), |path| path.display().to_string());
        ui.label(RichText::new(shown).monospace());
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
    ui.label(RichText::new("Folder layout for imported photos").strong());
    ui.horizontal(|ui| {
        for layout in Layout::ALL {
            let picked = ui.selectable_label(setup.layout == layout, text::layout_name(layout));
            messages.extend(picked.clicked().then_some(Msg::ChooseLayout(layout)));
        }
    });
    ui.label(RichText::new("How hard to look for duplicates").strong());
    ui.horizontal(|ui| {
        for depth in [Thoroughness::Quick, Thoroughness::Deep] {
            let picked = ui.selectable_label(setup.depth == depth, text::depth_name(depth));
            messages.extend(picked.clicked().then_some(Msg::ChooseDepth(depth)));
        }
    });
    messages
}

fn footer(setup: &Setup, ui: &mut egui::Ui) -> Vec<Msg> {
    let problem =
        setup.problem.clone().or_else(|| setup.overlaps().then(|| text::OVERLAP.to_owned()));
    if let Some(problem) = problem {
        ui.label(RichText::new(format!("Problem: {problem}")).color(theme::DANGER));
    }
    let ready = setup.request().is_some();
    primary(ui, text::SCAN, ready).clicked().then_some(Msg::StartScan).into_iter().collect()
}
