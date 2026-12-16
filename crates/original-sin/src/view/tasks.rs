//! The status line: the work under way in the background, each with how far
//! it has got and a way to stop it, then the last thing worth saying.

use eframe::egui::{self, ProgressBar};

use super::library::muted;
use crate::app::Msg;
use crate::app::library::{Library, Status};
use crate::app::tasks::{self, Kind, Task};
use crate::text;

/// Whether there is anything for the status line to show.
pub(super) fn wanted(library: &Library) -> bool {
    !running(library).is_empty() || library.notice.is_some()
}

/// The work to show: all of it, but for a first reading of the library,
/// which has the whole window to itself.
fn running(library: &Library) -> Vec<&Task> {
    let opening = library.status == Status::Opening;
    library.tasks.running().iter().filter(|task| !(opening && task.kind == Kind::Open)).collect()
}

pub(super) fn show(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.horizontal(|ui| {
        let running = running(library);
        let mut picked: Vec<Msg> =
            running.first().and_then(|task| row(task, ui)).into_iter().collect();
        picked.extend(the_rest(running.get(1..).unwrap_or_default(), ui));
        if let Some(notice) = &library.notice {
            if !running.is_empty() {
                ui.separator();
            }
            ui.label(notice);
            let dismiss = ui.small_button("\u{2716}").on_hover_text("Dismiss");
            picked.extend(dismiss.clicked().then(|| tasks::Msg::Dismiss.into()));
        }
        picked
    })
    .inner
}

/// The work beyond the first, in a menu so the line stays one line.
fn the_rest(others: &[&Task], ui: &mut egui::Ui) -> Vec<Msg> {
    if others.is_empty() {
        return Vec::new();
    }
    let menu = ui.menu_button(format!("{} more", others.len()), |ui| {
        others.iter().filter_map(|task| ui.horizontal(|ui| row(task, ui)).inner).collect()
    });
    menu.inner.unwrap_or_default()
}

/// A task's name, how far it has got, and the button that stops it.
fn row(task: &Task, ui: &mut egui::Ui) -> Option<Msg> {
    ui.label(task.name);
    let mut bar = ProgressBar::new(fraction(task.done, task.total))
        .desired_width(180.0)
        .animate(task.total == 0);
    if task.total > 0 {
        bar = bar.text(format!("{} of {}", text::count(task.done), text::count(task.total)));
    }
    ui.add(bar);
    if task.stopping {
        ui.label(muted("Stopping\u{2026}"));
        return None;
    }
    let stop = task.kind.stoppable() && ui.small_button("Stop").clicked();
    stop.then(|| tasks::Msg::Stop(task.kind).into())
}

#[expect(clippy::cast_precision_loss, reason = "a progress fraction")]
fn fraction(done: usize, total: usize) -> f32 {
    if total == 0 { 0.0 } else { done as f32 / total as f32 }
}
