//! How a question in plain words was read, beside the answer to it.

use eframe::egui::{self, Button, RichText};

use crate::app::Msg;
use crate::app::library::{Library, browse, relatives};

const HOVER: &str = "What you typed was read as this search. Click to put it in the search box \
    and change it. Words in quotes are searched for as they stand.";

/// The search a question was read as, which a click puts in the box, and
/// asking for a birthday that it turns on.
pub(super) fn read_as(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let Some(asked) = &library.asked else { return Vec::new() };
    let question = &asked.question;
    let birthday = question.unborn.as_ref().and_then(|name| birthday(library, name, ui));
    let text = RichText::new(format!("Read as  {}", question.search)).small();
    let button = ui.add(Button::new(text).truncate()).on_hover_text(HOVER);
    let search = || browse::Msg::Search(question.search.clone()).into();
    birthday.into_iter().chain(button.clicked().then(search)).collect()
}

/// Asks when someone was born; the question holds the name in small
/// letters.
fn birthday(library: &Library, name: &str, ui: &mut egui::Ui) -> Option<Msg> {
    let mut people = library.overview.people.iter().map(|(name, _)| name);
    let name = people.find(|known| known.to_lowercase() == name)?;
    let hover = format!("When {name} was born is not known, so photos of any age are shown.");
    let button = ui.small_button(format!("When was {name} born?")).on_hover_text(hover);
    button.clicked().then(|| relatives::Msg::Ask(name.clone()).into())
}
