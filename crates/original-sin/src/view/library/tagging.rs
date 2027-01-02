//! The Tag menu: a tag to type, and under it those in use to click, the
//! most used first and narrowed by what is typed.

use eframe::egui::{self, Button, ScrollArea};
use sin_catalog::{Edit, Tag};

use super::info::apply;
use super::{close_once_done, field, muted};
use crate::app::Msg;
use crate::app::library::{Field, Library, edit};
use crate::text;
use sin_cast::NearestFrom;

const WIDTH: f32 = 220.0;
const HEIGHT: f32 = 320.0;
/// The most tags listed; typing finds the rest.
const LISTED: usize = 50;

pub(super) fn show(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.set_max_width(WIDTH);
    let mut picked = field(library, ui, Field::Tag, "beach, Places/France");
    let typed = library.draft(Field::Tag);
    let (before, last) = typed.rsplit_once([',', ';']).unwrap_or(("", typed));
    picked.extend(clicked(library, last, ui).into_iter().flat_map(|tag| put(tag, before)));
    close_once_done(&picked, ui);
    picked
}

/// Lists the tags that hold what is typed, giving the one clicked.
fn clicked<'a>(library: &'a Library, typed: &str, ui: &mut egui::Ui) -> Option<&'a Tag> {
    let known = known(library, typed);
    let area = ScrollArea::vertical()
        .max_height(height(library, ui))
        .auto_shrink(false)
        .min_scrolled_height(0.0);
    let clicked = area.show(ui, |ui| known.into_iter().find(|tag| row(tag, ui)));
    clicked.inner.map(|(tag, _)| tag)
}

/// Room for every tag listed, so that the field stays put as they are
/// narrowed.
fn height(library: &Library, ui: &egui::Ui) -> f32 {
    let row = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
    let rows = library.overview.tags.len().min(LISTED);
    (row * f32::nearest_from(rows)).min(HEIGHT)
}

/// Puts the tag on the chosen photos, with those typed before what it was
/// found by.
fn put(tag: &Tag, before: &str) -> [Msg; 3] {
    [
        edit::Msg::Draft(Field::Tag, before.to_owned()).into(),
        edit::Msg::Commit(Field::Tag).into(),
        apply(Edit::AddTag(tag.clone())),
    ]
}

/// The tags in use that hold what is being typed, the most used first.
fn known<'a>(library: &'a Library, typed: &str) -> Vec<&'a (Tag, usize)> {
    let typed = typed.trim().to_lowercase();
    let tags = library.overview.tags.iter();
    let holds = |(tag, _): &&(Tag, usize)| tag.as_str().to_lowercase().contains(&typed);
    let mut tags: Vec<_> = tags.filter(holds).collect();
    tags.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
    tags.truncate(LISTED);
    tags
}

fn row((tag, count): &(Tag, usize), ui: &mut egui::Ui) -> bool {
    let button = Button::new(tag.as_str()).right_text(muted(text::count(*count)));
    ui.add(button).clicked()
}
