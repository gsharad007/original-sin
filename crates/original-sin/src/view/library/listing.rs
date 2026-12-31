//! What each tab of the collections lists, one row to a line: only the
//! rows in view are made.

use std::ops::Range;
use std::path::PathBuf;

use eframe::egui;
use sin_cast::SaturatingFrom;
use sin_catalog::{Collection, Country, Event, Tag, Trip, Year};

use super::fixed::row;
use super::sidebar::month_name;
use crate::app::Msg;
use crate::app::library::naming::{self, What};
use crate::app::library::{Library, Section, browse, edit, faces, family, relatives};
use crate::text;

/// How far in a row under another starts.
const INDENT: f32 = 12.0;

#[derive(Default)]
pub(super) struct Row {
    label: String,
    count: Option<usize>,
    indent: f32,
    chosen: bool,
    hover: Option<String>,
    click: Option<Msg>,
    /// What a right click offers.
    actions: Vec<(&'static str, Msg)>,
}

impl Row {
    fn new(library: &Library, label: String, count: usize, shows: Collection) -> Self {
        let chosen = library.collection == shows;
        let click = Some(browse::Msg::Show(shows).into());
        Self { label, count: Some(count), chosen, click, ..Self::default() }
    }

    fn under(self) -> Self {
        Self { indent: INDENT, ..self }
    }

    fn hover(self, hover: String) -> Self {
        Self { hover: Some(hover), ..self }
    }

    pub(super) fn show(self, ui: &mut egui::Ui) -> Vec<Msg> {
        let mut response = row(ui, self.chosen, (&self.label, self.indent, self.count));
        if let Some(hover) = self.hover {
            response = response.on_hover_text(hover);
        }
        let mut picked: Vec<Msg> = self.click.filter(|_| response.clicked()).into_iter().collect();
        if !self.actions.is_empty() {
            response.context_menu(|ui| {
                let clicked =
                    self.actions.into_iter().filter(|(name, _)| ui.button(*name).clicked());
                picked.extend(clicked.map(|(_, msg)| msg));
            });
        }
        picked
    }
}

/// How many rows a tab has.
pub(super) fn length(library: &Library, section: Section) -> usize {
    let o = &library.overview;
    match section {
        Section::Timeline => {
            o.roughly.len() + o.years.iter().map(|year| 1 + year.months.len()).sum::<usize>()
        }
        Section::Places => o.countries.iter().map(|country| 1 + country.towns.len()).sum(),
        Section::Albums => o.albums.len(),
        Section::Folders => o.folders.len(),
        Section::Tags => o.tags.len(),
        Section::Faces => library.faces.groups.len(),
        Section::Trips => o.trips.len(),
        Section::Events => o.events.len(),
        Section::Searches => o.searches.len(),
        Section::People | Section::Things | Section::Cameras => named(library, section).0.len(),
    }
}

/// Names, each with how many photos it has.
type Names = [(String, usize)];

/// The names a tab lists, and the collection each shows.
fn named(library: &Library, section: Section) -> (&Names, fn(String) -> Collection) {
    let o = &library.overview;
    match section {
        Section::People => (&o.people, Collection::Person),
        Section::Things => (&o.things, Collection::Thing),
        _ => (&o.cameras, Collection::Camera),
    }
}

/// The rows in this part of a tab's list.
pub(super) fn rows(library: &Library, section: Section, range: Range<usize>) -> Vec<Row> {
    let o = &library.overview;
    match section {
        Section::Timeline => {
            let years = o.years.iter().flat_map(|year| self::year(library, year));
            part(years.chain(roughly(library)), range, |row| row)
        }
        Section::Places => nested(o.countries.iter(), range, |found| country(library, found)),
        Section::Trips => part(o.trips.iter().rev(), range, |trip| self::trip(library, trip)),
        Section::Events => part(o.events.iter().rev(), range, |event| self::event(library, event)),
        Section::Faces => faces(library, range),
        other => plain(library, other, range),
    }
}

/// The rows `range` covers when each thing has some of its own under it.
fn nested<T, R: IntoIterator<Item = Row>>(
    things: impl Iterator<Item = T>,
    range: Range<usize>,
    rows: impl Fn(T) -> R,
) -> Vec<Row> {
    things.flat_map(rows).skip(range.start).take(range.len()).collect()
}

/// The tabs that list one thing after another.
fn plain(library: &Library, section: Section, range: Range<usize>) -> Vec<Row> {
    let o = &library.overview;
    match section {
        Section::Albums => part(o.albums.iter(), range, |(name, n)| album(library, name, *n)),
        Section::Searches => part(o.searches.iter(), range, |found| search(library, found)),
        Section::Folders => part(o.folders.iter(), range, |found| folder(library, found)),
        Section::Tags => part(o.tags.iter(), range, |found| tag(library, found)),
        Section::People => part(o.people.iter(), range, |found| person(library, found)),
        other => by_name(library, other, range),
    }
}

/// The tabs that list names and nothing more.
fn by_name(library: &Library, section: Section, range: Range<usize>) -> Vec<Row> {
    let (names, shows) = named(library, section);
    part(names.iter(), range, |(name, count)| {
        Row::new(library, name.clone(), *count, shows(name.clone()))
    })
}

fn folder(library: &Library, (folder, count): &(PathBuf, usize)) -> Row {
    let top = folder.as_os_str().is_empty();
    let label = if top { "(top)".to_owned() } else { folder.display().to_string() };
    Row::new(library, label.clone(), *count, Collection::Folder(folder.clone())).hover(label)
}

/// A keyword, further in the more others it is nested in.
fn tag(library: &Library, (tag, count): &(Tag, usize)) -> Row {
    let row = Row::new(library, tag.leaf().to_owned(), *count, Collection::Tag(tag.clone()));
    let actions = vec![
        ("Rename\u{2026}", naming::Msg::Ask(What::Keyword(tag.clone())).into()),
        ("Other words for it\u{2026}", naming::Msg::Ask(What::Words(tag.clone())).into()),
    ];
    let words: Vec<&str> = library.catalog.albums.synonyms_of(tag).collect();
    let hover = (!words.is_empty()).then(|| format!("Also {}", words.join(", ")));
    Row { indent: indented(tag.depth()), actions, hover, ..row }
}

/// How far in the row of a name of this many parts starts.
fn indented(parts: usize) -> f32 {
    INDENT * f32::from(u16::saturating_from(parts.saturating_sub(1)))
}

/// Someone named on photos.
fn person(library: &Library, (name, count): &(String, usize)) -> Row {
    let row = Row::new(library, name.clone(), *count, Collection::Person(name.clone()));
    let actions = vec![
        ("Rename\u{2026}", naming::Msg::Ask(What::Person(name.clone())).into()),
        ("Birthday and family\u{2026}", relatives::Msg::Ask(name.clone()).into()),
    ];
    Row { actions, ..row }
}

fn part<T>(
    items: impl Iterator<Item = T>,
    range: Range<usize>,
    make: impl Fn(T) -> Row,
) -> Vec<Row> {
    items.skip(range.start).take(range.len()).map(make).collect()
}

/// What was said of photos of which not even the year is known.
fn roughly(library: &Library) -> impl Iterator<Item = Row> {
    library
        .overview
        .roughly
        .iter()
        .map(|&(when, count)| Row::new(library, when.to_string(), count, Collection::Roughly(when)))
}

/// A year, which shows all of it, then its months, the latest first.
fn year(library: &Library, year: &Year) -> Vec<Row> {
    let whole = Row::new(library, year.year.to_string(), year.count, Collection::Year(year.year));
    let months = year.months.iter().rev().map(|&(month, count)| {
        let shows = Collection::Month(year.year, month);
        Row::new(library, month_name(month).to_owned(), count, shows).under()
    });
    std::iter::once(whole).chain(months).collect()
}

/// A country, which shows all of it, then its towns.
fn country(library: &Library, country: &Country) -> Vec<Row> {
    let name = &country.name;
    let whole = Row::new(library, name.clone(), country.count, Collection::Country(name.clone()));
    let towns = country.towns.iter().map(|(town, count)| {
        let shows = Collection::Town(name.clone(), town.clone());
        Row::new(library, town.clone(), *count, shows).under()
    });
    std::iter::once(whole).chain(towns).collect()
}

fn event(library: &Library, event: &Event) -> Row {
    let town = event.town.as_ref().map(|town| format!(" \u{b7} {town}")).unwrap_or_default();
    let label = format!("{}{town}", event.title());
    let shows = Collection::Event(event.first, event.last);
    Row::new(library, label.clone(), event.count, shows).hover(label)
}

fn trip(library: &Library, trip: &Trip) -> Row {
    let name = trip.name.as_deref().unwrap_or("Away");
    let far = text::count(usize::saturating_from(trip.farthest_km));
    let label = format!("{name} \u{b7} {}", trip.title());
    let hover = format!("{label} \u{b7} {far} km from home");
    Row::new(library, label, trip.count, Collection::Event(trip.first, trip.last)).hover(hover)
}

fn search(library: &Library, (name, words): &(String, String)) -> Row {
    let shows = Collection::Search(name.clone());
    let row = Row::new(library, name.clone(), 0, shows).hover(words.clone());
    let forget = ("Forget search", edit::Msg::ForgetSearch(name.clone()).into());
    Row { count: None, actions: vec![forget], ..row }
}

fn album(library: &Library, name: &str, count: usize) -> Row {
    let share = library.shares.get(name);
    let leaf = name.rsplit('/').next().unwrap_or(name);
    let label = if share.is_some() { format!("{leaf} (shared)") } else { leaf.to_owned() };
    let row = Row::new(library, label, count, Collection::Album(name.to_owned()));
    let hover = share.map(|share| shared_with(&share.people));
    let own = library.catalog.albums.count(name) > 0;
    let mut actions = if own { sharing(name, share.is_some()) } else { Vec::new() };
    actions.push(("Rename\u{2026}", naming::Msg::Ask(What::Album(name.to_owned())).into()));
    actions.push(("Delete album", edit::Msg::DeleteAlbum(name.to_owned()).into()));
    Row { indent: indented(name.split('/').count()), hover, actions, ..row }
}

/// Sharing the album with family, or no longer.
fn sharing(name: &str, shared: bool) -> Vec<(&'static str, Msg)> {
    let share =
        if shared { "Change who it is shared with\u{2026}" } else { "Share with family\u{2026}" };
    let mut actions = vec![(share, family::Msg::Open(name.to_owned()).into())];
    if shared {
        actions.push(("Stop keeping it shared", family::Msg::Stop(name.to_owned()).into()));
    }
    actions
}

fn shared_with(people: &std::collections::BTreeSet<String>) -> String {
    let people: Vec<&str> = people.iter().map(String::as_str).collect();
    format!("Shared in Google Drive with {}", people.join(", "))
}

/// The groups of unnamed faces that look alike, each a row to show.
fn faces(library: &Library, range: Range<usize>) -> Vec<Row> {
    part(library.faces.groups.iter().enumerate(), range, |(at, group)| {
        let guess = group.guess.as_ref().map(|guess| format!("{guess}?"));
        Row {
            label: guess.unwrap_or_else(|| format!("Person {}", at + 1)),
            count: Some(group.faces.len()),
            chosen: library.faces.chosen == Some(at),
            click: Some(faces::Msg::Choose(at).into()),
            ..Row::default()
        }
    })
}
