//! What a search can ask for, each with an example that a click adds to the
//! search.

use eframe::egui::{self, Grid};

use super::muted;
use crate::app::Msg;
use crate::app::library::{Library, browse};

/// What to type, and what it finds.
pub(crate) const EXAMPLES: [(&str, &str); 20] = [
    ("photos of Ada last summer", "a question; also how many, who, when and where"),
    ("beach sunset", "photos with both words, wherever they are written"),
    ("\"new year\"", "words exactly as they stand"),
    ("beach OR lake", "photos with either"),
    ("-beach", "photos without it"),
    ("(beach OR lake) -#kids", "brackets keep words together"),
    ("#family", "a keyword, or one of its other words"),
    ("@Ada", "someone on the photo"),
    ("children:Ada", "also parents:, siblings:, grandparents:, cousins: and family:"),
    ("place:Paris", "a town or a country; also album: and folder:"),
    ("date:2019..2021", "a stretch of time; also year:2023, before:2020-06 and date:1980s"),
    ("rating>=4", "stars; also label:red"),
    ("is:fav", "also picked, rejected, raw, edited, copy, video, blurry, blinking"),
    ("is:placed", "also dated, roughly, tagged, captioned, people, landscape, portrait"),
    ("shows:dog", "what Find saw in the photo; text: is what it read there"),
    ("camera:canon", "also lens: and type:raw or type:jpg"),
    ("iso>=1600", "also f<=2.8, mm:24..70 and shutter>=1/30"),
    ("mp>=20", "also width>=4000 and height>=3000"),
    ("size>=20mb", "how big the file is"),
    ("caption:birthday", "words in the caption; also note: and is:noted"),
];

/// The button that lists them, beside the search box.
pub(super) fn help(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    let menu = ui.menu_button("?", |ui| {
        let list = Grid::new("search-examples").num_columns(2).striped(true);
        list.show(ui, |ui| examples(library, ui)).inner
    });
    menu.response.on_hover_text("What a search can ask for");
    menu.inner.flatten()
}

fn examples(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    EXAMPLES.iter().fold(None, |added, line| example(library, line, ui).or(added))
}

fn example(library: &Library, (typed, finds): &(&str, &str), ui: &mut egui::Ui) -> Option<Msg> {
    let added = ui.button(*typed).on_hover_text("Add to the search").clicked();
    ui.label(muted(*finds));
    ui.end_row();
    let query = format!("{} {typed}", library.query.trim_end());
    added.then(|| browse::Msg::Search(query.trim_start().to_owned()).into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use sin_catalog::Query;

    /// An example with a filter spelt wrongly would search for its letters.
    #[test]
    fn every_example_is_understood() {
        for (typed, _) in EXAMPLES {
            let letters = Query::parse(typed).words();
            assert!(!letters.contains([':', '<', '>', '=', '#', '@', '(']), "{typed}: {letters}");
        }
    }
}
