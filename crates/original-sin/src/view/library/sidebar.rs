//! Collections down the left, each with a place that never moves: those
//! there is one of, then a tab for each other kind, and under the tabs one
//! list of what the tab holds. What is empty is dim, not missing.

use eframe::egui;
use sin_catalog::{Collection, Overview};

use super::fixed::{ROW, pane, row, tabs};
use super::{listing, muted};
use crate::app::Msg;
use crate::app::library::{Library, Section, browse, judging, looks};
use crate::view::reach;

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

pub(super) fn month_name(month: u8) -> &'static str {
    MONTHS.get(usize::from(month).wrapping_sub(1)).copied().unwrap_or("Unknown month")
}

pub(super) fn show(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.spacing_mut().item_spacing.y = 0.0;
    let mut picked = smart(library, ui);
    ui.add_space(6.0);
    picked.extend(sections(library, ui));
    ui.add_space(6.0);
    picked.extend(list(library, ui));
    picked
}

/// The collections there is one of.
fn smart(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let rows = judged(&library.overview).into_iter().chain(found(library));
    rows.flat_map(|(name, count, shows)| single(library, (name, count), shows, ui)).collect()
}

/// A collection's name, how many it holds if that is known, and itself.
type Smart = (&'static str, Option<usize>, Collection);

/// By what the user said of photos, or did not.
const fn judged(o: &Overview) -> [Smart; 8] {
    [
        ("All photos", Some(o.total), Collection::All),
        ("\u{2665} Favourites", Some(o.favorites), Collection::Favorites),
        ("\u{2691} Picked", Some(o.picked), Collection::Picked),
        ("\u{2716} Rejected", Some(o.rejected), Collection::Rejected),
        ("Thrown away", Some(o.trashed), Collection::Trashed),
        ("Untagged", Some(o.untagged), Collection::Untagged),
        ("No place", Some(o.unplaced), Collection::Unplaced),
        ("No date", Some(o.undated), Collection::Undated),
    ]
}

/// By what the library found in them.
fn found(library: &Library) -> [Smart; 5] {
    let (o, today) = (&library.overview, library.today);
    [
        ("On this day", None, Collection::OnThisDay(today.month().into(), today.day())),
        ("Copies and look-alikes", None, Collection::Duplicates),
        ("Blurry", Some(o.blurry), Collection::Blurry),
        ("Eyes shut", Some(o.closed_eyes), Collection::ClosedEyes),
        ("Bursts", Some(o.in_bursts), Collection::Bursts),
    ]
}

fn single(
    library: &Library,
    (name, count): (&str, Option<usize>),
    shows: Collection,
    ui: &mut egui::Ui,
) -> Vec<Msg> {
    let response = row(ui, library.collection == shows, (name, 0.0, count));
    let mut picked: Vec<Msg> = Vec::new();
    if shows == Collection::Bursts {
        response.context_menu(|ui| {
            let keep = ui.button("Keep the best of each burst").clicked();
            picked.extend(keep.then(|| judging::Msg::KeepBest.into()));
        });
    }
    picked.extend(response.clicked().then(|| browse::Msg::Show(shows).into()));
    picked
}

fn sections(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    let filled = |section| listing::length(library, section) > 0;
    let all = Section::ALL.iter().map(|&section| (section, section.name(), filled(section)));
    let clicked = ui.scope(|ui| tabs(ui, 3, all, library.looks.section)).inner;
    clicked.map(|section| looks::Msg::Section(section).into())
}

/// What the tab holds, drawn only where it is in view.
fn list(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let section = library.looks.section;
    let length = listing::length(library, section);
    if length == 0 {
        ui.label(muted(nothing(section)));
    }
    let area = pane(section.name());
    reach::list(ui, ui.available_rect_before_wrap());
    let shown = area.show_rows(ui, ROW, length, |ui, range| {
        let rows = listing::rows(library, section, range);
        rows.into_iter().flat_map(|row| row.show(ui)).collect()
    });
    shown.inner
}

/// What would fill an empty tab.
const NOTHING: [(Section, &str); 12] = [
    (Section::Timeline, "No dated photos yet."),
    (Section::Albums, "Choose photos, then Add to album below."),
    (Section::Folders, "No folders yet."),
    (Section::Tags, "Choose photos, then Tag below."),
    (Section::People, "Name someone in Info to list them here."),
    (Section::Searches, "Search, then Save search above."),
    (Section::Places, "Tools \u{203a} Find names the places."),
    (Section::Trips, "Days away from home show here."),
    (Section::Events, "Photos taken close together show here."),
    (Section::Faces, "Tools \u{203a} Find looks for faces."),
    (Section::Things, "Tools \u{203a} Find looks for what photos show."),
    (Section::Cameras, "No photo names its camera."),
];

fn nothing(section: Section) -> &'static str {
    NOTHING.iter().find(|(there, _)| *there == section).map_or("", |(_, says)| says)
}
