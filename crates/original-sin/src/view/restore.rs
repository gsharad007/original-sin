//! The dialog that restores from a backup: the two folders, how they
//! compare, and what to bring back. Every line has its place from the
//! start, so that nothing moves as the answers come in.

use std::path::{Path, PathBuf};

use eframe::egui::{self, Button, Id, Modal, ProgressBar, RichText, vec2};
use sin_backup::{Found, Lot};
use sin_cast::NearestFrom;

use super::library::fixed::{ROW, line, slot};
use super::library::muted;
use super::widgets::{plain, primary};
use crate::app::library::backup::files;
use crate::app::restore::{End, Msg as Restoring, Part, Restore};
use crate::app::tasks::{Kind, Task};
use crate::app::{App, Msg};
use crate::{text, theme};

mod notes;

/// The dialog's width, that of its names, and its height under the folders.
const WIDTH: f32 = 520.0;
const NAME: f32 = 56.0;
const CHOOSE: f32 = 80.0;
const ANSWER: f32 = 176.0;
/// How many files are named under the pointer.
const NAMED: usize = 12;

const GUIDE: &str = "Choose the folder your backup is in, then the library to bring it back to: \
                        the one it was made of, or an empty folder for a new one. Nothing is \
                        copied before you have seen what would be.";

pub(super) fn show(app: &App, ui: &egui::Ui) -> Vec<Msg> {
    let Some(restore) = &app.restore else { return Vec::new() };
    let task = app.library.tasks.get(Kind::Restore);
    let shown = Modal::new(Id::unique("restore")).show(ui.ctx(), |ui| dialog((restore, task), ui));
    let closed = shown.should_close().then_some(Restoring::Close);
    shown.inner.into_iter().chain(closed).map(Msg::from).collect()
}

fn dialog((restore, task): (&Restore, Option<&Task>), ui: &mut egui::Ui) -> Vec<Restoring> {
    ui.set_width(WIDTH);
    ui.label(RichText::new("Restore from a backup").strong().size(16.0));
    ui.add_space(6.0);
    let mut picked = folders(restore, task.is_none(), ui);
    ui.add_space(6.0);
    picked.extend(slot(ui, ("compared", ANSWER), |ui| answer(restore, task, ui)));
    picked.extend(buttons(restore, task.is_none(), ui));
    picked
}

fn folders(restore: &Restore, idle: bool, ui: &mut egui::Ui) -> Vec<Restoring> {
    let both =
        [("Backup", &restore.backup, End::Backup), ("Library", &restore.library, End::Library)];
    let clicked = both.into_iter().filter(|(name, chosen, _)| {
        ui.horizontal(|ui| folder(name, (chosen.as_deref(), idle), ui)).inner
    });
    clicked.map(|(.., end)| Restoring::Browse(end)).collect()
}

/// One of the two folders, and whether the way to choose it was clicked.
fn folder(name: &str, (chosen, idle): (Option<&Path>, bool), ui: &mut egui::Ui) -> bool {
    let shown = chosen.map_or_else(|| "Not chosen".to_owned(), |path| path.display().to_string());
    line(ui, NAME, name);
    let left = ui.spacing().item_spacing.x.mul_add(-2.0, WIDTH - NAME - CHOOSE);
    line(ui, left, muted(shown));
    let button = ui.add_enabled(idle, Button::new("Choose\u{2026}").min_size(vec2(CHOOSE, ROW)));
    let label = format!("{name}\u{2026}");
    button.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, idle, &label));
    button.clicked()
}

/// What there is to say so far.
fn answer(restore: &Restore, task: Option<&Task>, ui: &mut egui::Ui) -> Vec<Restoring> {
    match (task, &restore.found) {
        (Some(task), _) => comparing(task, ui),
        (None, Some(Ok(found))) => return compared(restore, found, ui),
        (None, Some(Err(why))) => drop(ui.label(RichText::new(why).color(theme::DANGER))),
        (None, None) if restore.stopped => return stopped(ui),
        (None, None) => drop(ui.label(muted(GUIDE))),
    }
    Vec::new()
}

fn comparing(task: &Task, ui: &mut egui::Ui) {
    let (done, total) = (text::count(task.done), text::count(task.total));
    let share = f32::nearest_from(task.done) / f32::nearest_from(task.total.max(1));
    ui.label("Comparing the two. Nothing is copied yet.");
    ui.add(ProgressBar::new(share).animate(task.total == 0));
    ui.label(muted(format!("{done} of {total} files")));
}

fn stopped(ui: &mut egui::Ui) -> Vec<Restoring> {
    ui.label("Stopped before the two were compared.");
    let again = ui.button("Compare again").clicked();
    again.then_some(Restoring::Again).into_iter().collect()
}

/// How the two compare, and which files to bring back.
fn compared(restore: &Restore, found: &Found, ui: &mut egui::Ui) -> Vec<Restoring> {
    let picked = Part::ALL.into_iter().filter_map(|part| row(restore, part, ui)).collect();
    let same = text::count(found.same);
    ui.label(muted(format!("{same} files are the same in both and stay as they are.")));
    for note in notes::all(found) {
        ui.label(muted(note).small());
    }
    picked
}

/// One part, to be asked for or not, or the way to look for damage.
fn row(restore: &Restore, part: Part, ui: &mut egui::Ui) -> Option<Restoring> {
    let unsought = part == Part::Damaged && !restore.deep;
    if unsought { look_closer(ui) } else { tick((part, restore.lot(part)?), restore, ui) }
}

fn tick((part, lot): (Part, &Lot), restore: &Restore, ui: &mut egui::Ui) -> Option<Restoring> {
    let some = !lot.files.is_empty();
    let mut on = some && restore.wanted.has(part);
    let label = format!("{}: {}", title(part), size(lot));
    let ticked = ui.add_enabled(some, egui::Checkbox::new(&mut on, label));
    let hover = format!("{}\n\n{}", meaning(part), named(&lot.files));
    ticked.on_hover_text(hover).changed().then_some(Restoring::Want(part, on))
}

fn look_closer(ui: &mut egui::Ui) -> Option<Restoring> {
    let look = ui.button("Look for damaged files").on_hover_text(
        "Reads every file in both folders and compares them, to find those that went bad on \
            the disk. Slower.",
    );
    look.clicked().then_some(Restoring::Deep)
}

const fn title(part: Part) -> &'static str {
    match part {
        Part::Missing => "Missing from the library",
        Part::Damaged => "Damaged",
        Part::Changed => "Changed since the backup",
    }
}

const fn meaning(part: Part) -> &'static str {
    match part {
        Part::Missing => "In the backup but not in the library.",
        Part::Damaged => {
            "Of the same size and date in both, yet not the same. Look at a few before taking \
                the backup's."
        }
        Part::Changed => "Usually newer in the library. Tick to go back to how they were.",
    }
}

/// "12 files, 34 MB".
fn size(lot: &Lot) -> String {
    let count = files(lot.files.len());
    if lot.files.is_empty() { count } else { format!("{count}, {}", text::human_bytes(lot.bytes)) }
}

/// The first files, one a line, and how many more there are.
fn named(files: &[PathBuf]) -> String {
    let more = files.len().saturating_sub(NAMED);
    let more = (more > 0).then(|| format!("and {} more", text::count(more)));
    let names = files.iter().take(NAMED).map(|file| file.display().to_string());
    names.chain(more).collect::<Vec<_>>().join("\n")
}

/// Agreeing to what would be copied, or not.
fn buttons(restore: &Restore, idle: bool, ui: &mut egui::Ui) -> Option<Restoring> {
    let asked = Some(restore.asked_for()).filter(|(files, _)| idle && *files > 0);
    let row = |ui: &mut egui::Ui| {
        let start = primary(ui, "Bring back", asked.is_some()).clicked();
        let close = plain(ui, text::CANCEL, true).clicked();
        ui.label(muted(asked.map(outlook).unwrap_or_default()));
        start.then_some(Restoring::Start).or_else(|| close.then_some(Restoring::Close))
    };
    ui.horizontal(row).inner
}

/// What the button would do.
fn outlook((count, bytes): (usize, u64)) -> String {
    format!("Copies {}, {}", files(count), text::human_bytes(bytes))
}
