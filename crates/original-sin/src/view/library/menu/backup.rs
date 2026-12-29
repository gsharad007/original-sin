//! The Backup menu: each folder the library is backed up to, and the ways
//! to run it.

use std::path::Path;

use eframe::egui;

use crate::app::Msg;
use crate::app::library::Library;
use crate::app::library::backup::{Msg as Backup, Place};
use crate::view::library::muted;

const HOW: &str = "Copies what is new or changed, reads each new copy back to check it, and never \
                    deletes anything from the backup.";
const DEEP: &str = "Also reads every copy already in the backup and compares it with the \
                    library, to find copies that went bad. Slower.";
const MORE: &str = "Backs up to one more folder, so that the photos are safe on several disks.";
const AFTER: &str = "Backs up to each folder that is plugged in as soon as an import ends, so \
                    that new photos are never in one place alone.";

/// What a button says, what it says of itself, and what it does.
type Choice = (&'static str, &'static str, Backup);

pub(super) fn show(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let places = library.backup_places();
    if places.is_empty() {
        return buttons([("Back up to a folder\u{2026}", HOW, Backup::Choose)], ui);
    }
    let mut picked: Vec<Msg> = places.iter().flat_map(|place| one(place, ui)).collect();
    ui.separator();
    picked.extend(buttons(everywhere(), ui));
    picked.extend(after_import(library.backups.after_import, ui));
    picked
}

fn buttons<const N: usize>(choices: [Choice; N], ui: &mut egui::Ui) -> Vec<Msg> {
    let clicked = |(name, hover, _): &Choice| ui.button(*name).on_hover_text(*hover).clicked();
    choices.into_iter().filter(clicked).map(|(.., msg)| msg.into()).collect()
}

/// One folder and when it last was backed up to, with what can be done
/// there alone.
fn one(place: &Place, ui: &mut egui::Ui) -> Vec<Msg> {
    let name = format!("To {}", place.folder.display());
    let shown = ui.menu_button(name, |ui| buttons(here(&place.folder), ui));
    ui.label(muted(when(place)));
    shown.inner.unwrap_or_default()
}

fn here(folder: &Path) -> [Choice; 3] {
    let folder = || folder.to_path_buf();
    [
        ("Back up here now", HOW, Backup::To(folder(), false)),
        ("Check every copy here", DEEP, Backup::To(folder(), true)),
        ("Stop backing up here", "What is there stays.", Backup::Forget(folder())),
    ]
}

const fn everywhere() -> [Choice; 3] {
    [
        ("Back up now", HOW, Backup::Run { deep: false }),
        ("Check every copy, then back up", DEEP, Backup::Run { deep: true }),
        ("Back up to another folder too\u{2026}", MORE, Backup::Choose),
    ]
}

fn when(place: &Place) -> String {
    let day = place.last.as_ref().and_then(|last| last.split(' ').next());
    let day = day.map(|day| format!("Last backed up in full {day}"));
    day.unwrap_or_else(|| "Not backed up in full yet".to_owned())
}

fn after_import(on: bool, ui: &mut egui::Ui) -> Option<Msg> {
    let mut on = on;
    let switched = ui.checkbox(&mut on, "Back up after every import").on_hover_text(AFTER);
    switched.changed().then(|| Backup::AfterImport(on).into())
}
