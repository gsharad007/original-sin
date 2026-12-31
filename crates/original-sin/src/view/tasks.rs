//! The status line: the work under way in the background, each with how far
//! it has got and a way to stop it, then the last thing worth saying.

use eframe::egui::{self, Button, ProgressBar, vec2};

use super::library::fixed::{cell, cross, line};
use crate::app::Msg;
use crate::app::library::{Library, Status};
use crate::app::tasks::{self, Kind, Task};
use crate::text;
use sin_cast::NearestFrom;

/// The widths of the places in the line.
const NAME: f32 = 170.0;
const PROGRESS: f32 = 150.0;
const STOP: f32 = 68.0;
const MORE: f32 = 60.0;

/// The work to show: all of it, but for a first reading of the library,
/// which has the whole window to itself.
fn running(library: &Library) -> Vec<&Task> {
    let opening = library.status == Status::Opening;
    library.tasks.running().iter().filter(|task| !(opening && task.kind == Kind::Open)).collect()
}

/// The first work under way, and the rest in a menu.
pub(super) fn work(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let running = running(library);
    let first = running.first();
    let width = 2.0f32.mul_add(ui.spacing().item_spacing.x, NAME + PROGRESS + STOP);
    let first = cell(ui, width, |ui| first.and_then(|task| row(task, ui)));
    let others = running.get(1..).unwrap_or_default();
    let rest = cell(ui, MORE, |ui| the_rest(others, ui));
    first.into_iter().chain(rest).collect()
}

/// The last thing worth saying, after the cross that dismisses it.
pub(super) fn notice(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    let notice = library.notice.as_ref()?;
    let dismissed = cross(ui, true, "Dismiss");
    ui.add(egui::Label::new(notice).truncate());
    dismissed.then(|| tasks::Msg::Dismiss.into())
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
    let (name, unit) = said(task);
    line(ui, NAME, name);
    let mut bar = ProgressBar::new(fraction(task.done, task.total))
        .desired_width(PROGRESS)
        .animate(task.total == 0);
    if task.total > 0 {
        let (done, total) = (text::count(task.done), text::count(task.total));
        bar = bar.text(format!("{done} of {total}{unit}"));
    }
    ui.add(bar);
    let label = if task.stopping { "Stopping\u{2026}" } else { "Stop" };
    let can = task.kind.stoppable() && !task.stopping;
    let stop = Button::new(label).small().min_size(vec2(STOP, 0.0));
    ui.add_enabled(can, stop).clicked().then(|| tasks::Msg::Stop(task.kind).into())
}

/// What a task is called now, and what it is counted in.
const fn said(task: &Task) -> (&'static str, &'static str) {
    if task.fetching { ("Downloading the model", " MB") } else { (task.name, "") }
}

fn fraction(done: usize, total: usize) -> f32 {
    if total == 0 { 0.0 } else { f32::nearest_from(done) / f32::nearest_from(total) }
}
