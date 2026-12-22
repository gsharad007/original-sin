//! Collections down the left: smart views, albums, saved searches, dates,
//! events, folders, tags, people, unnamed faces, things, cameras and places.
//! Only what has something in it is listed.

use eframe::egui::{self, CollapsingHeader, ScrollArea};
use sin_catalog::{Collection, Country, Event, Overview, Trip, Year};

use crate::app::Msg;
use crate::app::library::{Library, browse, edit, family, judging};
use crate::text;
use sin_cast::SaturatingFrom;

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

/// A row that shows `collection` when clicked.
fn choice(library: &Library, ui: &mut egui::Ui, text: &str, collection: Collection) -> Option<Msg> {
    let chosen = library.collection == collection;
    ui.selectable_label(chosen, text).clicked().then(|| browse::Msg::Show(collection).into())
}

fn entry(
    library: &Library,
    ui: &mut egui::Ui,
    label: &str,
    count: usize,
    collection: Collection,
) -> Option<Msg> {
    choice(library, ui, &format!("{label}   {}", text::count(count)), collection)
}

/// A row with one right-click action, such as deleting the album it shows.
fn with_action(
    library: &Library,
    ui: &mut egui::Ui,
    (text, hover): (&str, Option<&str>),
    collection: Collection,
    actions: Vec<(&str, Msg)>,
) -> Vec<Msg> {
    let mut row = ui.selectable_label(library.collection == collection, text);
    if let Some(hover) = hover {
        row = row.on_hover_text(hover);
    }
    let mut picked: Vec<Msg> =
        row.clicked().then(|| browse::Msg::Show(collection).into()).into_iter().collect();
    row.context_menu(|ui| {
        let clicked = actions.into_iter().filter(|(action, _)| ui.button(*action).clicked());
        picked.extend(clicked.map(|(_, msg)| msg));
    });
    picked
}

/// The header of a section listing `count` things, which stays open or
/// shut as the count changes; `None` when there is nothing to list.
pub(super) fn titled(title: &str, count: usize) -> Option<CollapsingHeader<'static>> {
    let text = format!("{title} ({})", text::count(count));
    (count > 0).then(|| CollapsingHeader::new(text).id_salt(("section", title)))
}

/// A collapsible section; whatever its body picks.
fn section(
    ui: &mut egui::Ui,
    header: CollapsingHeader<'_>,
    body: impl FnOnce(&mut egui::Ui) -> Vec<Msg>,
) -> Vec<Msg> {
    header.show(ui, body).body_returned.unwrap_or_default()
}

pub(super) fn show(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = Vec::new();
    ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        picked.extend(smart(library, ui));
        picked.extend(albums(library, ui));
        picked.extend(searches(library, ui));
        picked.extend(dates(library, ui));
        picked.extend(trips(library, ui));
        picked.extend(events(library, ui));
        picked.extend(grouped(library, ui));
        picked.extend(places(library, ui));
    });
    picked
}

fn smart(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let o = &library.overview;
    let (month, day) = library.today;
    let rows = [
        ("All photos", o.total, Collection::All),
        ("\u{2665} Favourites", o.favorites, Collection::Favorites),
        ("\u{2691} Picked", o.picked, Collection::Picked),
        ("\u{2716} Rejected", o.rejected, Collection::Rejected),
        ("Untagged", o.untagged, Collection::Untagged),
        ("No place", o.unplaced, Collection::Unplaced),
        ("No date", o.undated, Collection::Undated),
    ];
    let mut picked: Vec<Msg> = rows
        .into_iter()
        .filter(|&(_, count, ref c)| count > 0 || *c == Collection::All || library.collection == *c)
        .filter_map(|(label, count, c)| entry(library, ui, label, count, c))
        .collect();
    picked.extend(choice(library, ui, "On this day", Collection::OnThisDay(month, day)));
    picked.extend(choice(library, ui, "Copies and look-alikes", Collection::Duplicates));
    picked.extend(to_review(library, ui));
    picked
}

/// Photos judged blurry or with eyes shut, and bursts with a way to keep
/// only the best of each; shown once something is found.
fn to_review(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let o = &library.overview;
    let rows = [
        ("Blurry", o.blurry, Collection::Blurry),
        ("Eyes shut", o.closed_eyes, Collection::ClosedEyes),
    ];
    let shown =
        |count: usize, collection: &Collection| count > 0 || library.collection == *collection;
    let mut picked: Vec<Msg> = rows
        .into_iter()
        .filter(|(_, count, collection)| shown(*count, collection))
        .filter_map(|(label, count, collection)| entry(library, ui, label, count, collection))
        .collect();
    if shown(o.in_bursts, &Collection::Bursts) {
        picked.extend(bursts(library, ui));
    }
    picked
}

/// The bursts, with a way to keep only the best of each.
fn bursts(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let text = format!("Bursts   {}", text::count(library.overview.in_bursts));
    let hover = "Photos taken one after another, each run together, its best marked.";
    let keep = ("Keep the best of each burst", judging::Msg::KeepBest.into());
    with_action(library, ui, (&text, Some(hover)), Collection::Bursts, vec![keep])
}

fn albums(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let albums = &library.overview.albums;
    let Some(header) = titled("Albums", albums.len()) else { return Vec::new() };
    section(ui, header.default_open(true), |ui| {
        let mut picked = Vec::new();
        for (name, count) in albums {
            let share = library.shares.get(name);
            let text =
                format!("{name}   {count}{}", if share.is_some() { "   shared" } else { "" });
            let hover = share.map(|share| shared_with(&share.people));
            let album = Collection::Album(name.clone());
            let actions = album_actions(name, share.is_some());
            picked.extend(with_action(library, ui, (&text, hover.as_deref()), album, actions));
        }
        picked
    })
}

/// Sharing the album with family, or no longer, and deleting it.
fn album_actions(name: &str, shared: bool) -> Vec<(&'static str, Msg)> {
    let share = if shared { "Share with more people\u{2026}" } else { "Share with family\u{2026}" };
    let mut actions = vec![(share, family::Msg::Open(name.to_owned()).into())];
    if shared {
        actions.push(("Stop keeping it shared", family::Msg::Stop(name.to_owned()).into()));
    }
    actions.push(("Delete album", edit::Msg::DeleteAlbum(name.to_owned()).into()));
    actions
}

fn shared_with(people: &std::collections::BTreeSet<String>) -> String {
    let people: Vec<&str> = people.iter().map(String::as_str).collect();
    format!("Shared in Google Drive with {}", people.join(", "))
}

fn searches(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let searches = &library.overview.searches;
    let Some(header) = titled("Saved searches", searches.len()) else { return Vec::new() };
    section(ui, header, |ui| {
        let mut picked = Vec::new();
        for (name, query) in searches {
            let forget = ("Forget search", edit::Msg::ForgetSearch(name.clone()).into());
            let search = Collection::Search(name.clone());
            picked.extend(with_action(library, ui, (name, Some(query)), search, vec![forget]));
        }
        picked
    })
}

fn dates(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    if library.overview.years.is_empty() {
        return Vec::new();
    }
    section(ui, CollapsingHeader::new("Timeline").default_open(true), |ui| {
        let years = library.overview.years.iter().rev();
        years.flat_map(|year| self::year(library, ui, year)).collect()
    })
}

fn year(library: &Library, ui: &mut egui::Ui, year: &Year) -> Vec<Msg> {
    let header = CollapsingHeader::new(format!("{}   {}", year.year, text::count(year.count)))
        .id_salt(year.year);
    section(ui, header, |ui| {
        let whole = Collection::Year(year.year);
        let mut picked: Vec<Msg> =
            entry(library, ui, "Whole year", year.count, whole).into_iter().collect();
        for &(month, count) in &year.months {
            let at = Collection::Month(year.year, month);
            picked.extend(entry(library, ui, month_name(month), count, at));
        }
        picked
    })
}

/// Runs of photos taken close together, newest first, under their years.
fn events(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let events: Vec<&Event> = library.overview.events.iter().rev().collect();
    let Some(header) = titled("Events", events.len()) else { return Vec::new() };
    section(ui, header, |ui| {
        let years = events.chunk_by(|a, b| a.year() == b.year());
        years.flat_map(|year| events_in(library, ui, year)).collect()
    })
}

fn events_in(library: &Library, ui: &mut egui::Ui, events: &[&Event]) -> Vec<Msg> {
    let year = events.first().map_or(0, |event| event.year());
    let header =
        CollapsingHeader::new(format!("{year} ({})", events.len())).id_salt(("events", year));
    section(ui, header, |ui| {
        let rows = events.iter().map(|event| {
            let town =
                event.town.as_ref().map(|town| format!(" \u{b7} {town}")).unwrap_or_default();
            let text = format!("{}{town}   {}", event.days(), event.count);
            let collection = Collection::Event(event.first, event.last);
            let row = ui.selectable_label(library.collection == collection, text);
            row.on_hover_text(event.title()).clicked().then(|| browse::Msg::Show(collection).into())
        });
        rows.flatten().collect()
    })
}

/// Days away from home, newest first, under their years.
fn trips(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let trips: Vec<&Trip> = library.overview.trips.iter().rev().collect();
    let Some(header) = titled("Trips", trips.len()) else { return Vec::new() };
    section(ui, header, |ui| {
        let years = trips.chunk_by(|a, b| a.year() == b.year());
        years.flat_map(|year| trips_in(library, ui, year)).collect()
    })
}

fn trips_in(library: &Library, ui: &mut egui::Ui, trips: &[&Trip]) -> Vec<Msg> {
    let year = trips.first().map_or(0, |trip| trip.year());
    let header =
        CollapsingHeader::new(format!("{year} ({})", trips.len())).id_salt(("trips", year));
    section(ui, header, |ui| {
        let rows = trips.iter().map(|trip| {
            let name = trip.name.as_deref().unwrap_or("Away");
            let text = format!("{name} \u{b7} {}   {}", trip.days(), trip.count);
            let far = format!(
                "{} \u{b7} {} km from home",
                trip.title(),
                text::count(usize::saturating_from(trip.farthest_km))
            );
            let collection = Collection::Event(trip.first, trip.last);
            let row = ui.selectable_label(library.collection == collection, text);
            row.on_hover_text(far).clicked().then(|| browse::Msg::Show(collection).into())
        });
        rows.flatten().collect()
    })
}

fn grouped(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let o: &Overview = &library.overview;
    let mut picked = folders(library, ui);
    picked.extend(tags(library, ui));
    picked.extend(named(library, ui, ("People", &o.people), Collection::Person));
    picked.extend(super::faces::sidebar(library, ui));
    picked.extend(named(library, ui, ("Things", &o.things), Collection::Thing));
    picked.extend(named(library, ui, ("Cameras", &o.cameras), Collection::Camera));
    picked
}

fn folders(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let folders = &library.overview.folders;
    let Some(header) = titled("Folders", folders.len()) else { return Vec::new() };
    section(ui, header, |ui| {
        let mut picked = Vec::new();
        for (folder, count) in folders {
            let label = if folder.as_os_str().is_empty() {
                "(top)".to_owned()
            } else {
                folder.display().to_string()
            };
            picked.extend(entry(library, ui, &label, *count, Collection::Folder(folder.clone())));
        }
        picked
    })
}

fn tags(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let tags = &library.overview.tags;
    let Some(header) = titled("Tags", tags.len()) else { return Vec::new() };
    section(ui, header, |ui| {
        let mut picked = Vec::new();
        for (tag, count) in tags {
            let label = format!("{}{}", "  ".repeat(tag.depth().saturating_sub(1)), tag.leaf());
            picked.extend(entry(library, ui, &label, *count, Collection::Tag(tag.clone())));
        }
        picked
    })
}

fn named(
    library: &Library,
    ui: &mut egui::Ui,
    (title, rows): (&str, &[(String, usize)]),
    make: fn(String) -> Collection,
) -> Vec<Msg> {
    let Some(header) = titled(title, rows.len()) else { return Vec::new() };
    section(ui, header, |ui| {
        let mut picked = Vec::new();
        for (name, count) in rows {
            picked.extend(entry(library, ui, name, *count, make(name.clone())));
        }
        picked
    })
}

fn places(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let countries = &library.overview.countries;
    let Some(header) = titled("Places", countries.len()) else { return Vec::new() };
    section(ui, header, |ui| {
        countries.iter().flat_map(|country| self::country(library, ui, country)).collect()
    })
}

fn country(library: &Library, ui: &mut egui::Ui, country: &Country) -> Vec<Msg> {
    let header =
        CollapsingHeader::new(format!("{}   {}", country.name, text::count(country.count)))
            .id_salt(("country", &country.name));
    section(ui, header, |ui| {
        let whole = Collection::Country(country.name.clone());
        let mut picked: Vec<Msg> =
            entry(library, ui, "Whole country", country.count, whole).into_iter().collect();
        for (town, count) in &country.towns {
            let at = Collection::Town(country.name.clone(), town.clone());
            picked.extend(entry(library, ui, town, *count, at));
        }
        picked
    })
}

pub(super) fn month_name(month: u8) -> &'static str {
    MONTHS.get(usize::from(month).wrapping_sub(1)).copied().unwrap_or("Unknown month")
}
