use eframe::egui::{self, CursorIcon, Panel, RichText, Sense};
use egui_extras::{Column, TableBuilder};

use super::describe::describe;
use super::review;
use super::widgets::{badge, card, muted, path_label, primary};
use crate::model::{Bucket, Commit, Filter, Findings, Msg};
use crate::text;
use crate::theme;

pub(super) fn show(findings: &Findings, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut messages = Vec::new();
    Panel::bottom("commit").show(ui, |ui| messages.extend(commit_bar(findings, ui)));
    messages.extend(summary(findings, ui));
    if findings.filter == Filter::Only(Bucket::NeedsReview) {
        messages.extend(review::show(findings, ui));
    } else {
        messages.extend(table(findings, ui));
    }
    messages
}

fn summary(findings: &Findings, ui: &mut egui::Ui) -> Vec<Msg> {
    let tally = findings.tally;
    let cards = [
        (Bucket::ToImport, tally.to_import, "new"),
        (Bucket::NeedsReview, tally.needs_review, "for you to decide"),
        (Bucket::AlreadyHave, tally.already_have, "already in your library"),
        (Bucket::Duplicate, tally.duplicates, "repeated in the import"),
    ];
    let cards: Vec<_> = cards.into_iter().filter(|(_, count, _)| *count > 0).collect();
    let mut messages = Vec::new();
    ui.columns(cards.len().max(1), |columns| {
        for (column, (bucket, count, caption)) in columns.iter_mut().zip(cards) {
            messages.extend(stat_card(column, findings.filter, (bucket, count, caption)));
        }
    });
    messages
}

fn stat_card(
    ui: &mut egui::Ui,
    current: Filter,
    (bucket, count, caption): (Bucket, usize, &str),
) -> Option<Msg> {
    let selected = current == Filter::Only(bucket);
    let color = theme::bucket_color(bucket);
    let shown = card(ui, selected.then_some(color), |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(RichText::new(count.to_string()).size(30.0).strong().color(color));
        ui.label(muted(caption));
    });
    let click = shown.response.interact(Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    let target = if selected { Filter::Everything } else { Filter::Only(bucket) };
    click.clicked().then_some(Msg::Show(target))
}

fn table(findings: &Findings, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut messages = Vec::new();
    TableBuilder::new(ui)
        .striped(true)
        .sense(Sense::click())
        .column(Column::exact(130.0))
        .column(Column::initial(380.0).clip(true))
        .column(Column::remainder().clip(true))
        .header(24.0, header)
        .body(|body| {
            body.rows(28.0, findings.visible.len(), |row| {
                messages.extend(table_row(findings, row));
            });
        });
    messages
}

fn header(mut header: egui_extras::TableRow<'_, '_>) {
    for title in ["Status", "File", "Detail"] {
        header.col(|ui| {
            ui.strong(title);
        });
    }
}

fn table_row(findings: &Findings, mut row: egui_extras::TableRow<'_, '_>) -> Option<Msg> {
    let index = *findings.visible.get(row.index())?;
    let (judgement, action) = findings.row(index)?;
    let described = describe(judgement, action);
    row.col(|ui| badge(ui, described.label, theme::bucket_color(described.bucket)));
    row.col(|ui| path_label(ui, &judgement.takeout));
    row.col(|ui| {
        ui.label(muted(described.detail));
    });
    row.response().clicked().then(|| Msg::Select(judgement.takeout.clone()))
}

fn commit_bar(findings: &Findings, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut messages = Vec::new();
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            messages.extend(match findings.commit {
                Commit::Idle => idle_buttons(findings, ui),
                Commit::Confirming => confirm_buttons(findings, ui),
            });
        });
    });
    messages
}

/// What to do next, the likeliest at the right: settling the doubts while
/// there are any, else copying, which takes one click as nothing is lost.
fn idle_buttons(findings: &Findings, ui: &mut egui::Ui) -> Vec<Msg> {
    let tally = findings.tally;
    let reviewing = findings.filter == Filter::Only(Bucket::NeedsReview);
    let review = tally.undecided > 0 && !reviewing;
    let mut messages = Vec::new();
    if review {
        messages.extend(review_button(tally.undecided, ui));
    }
    messages.extend(copy_button(findings, !review, ui));
    messages.extend(asides(ui));
    ui.label(muted(outlook(findings)));
    messages
}

fn review_button(undecided: usize, ui: &mut egui::Ui) -> Option<Msg> {
    let clicked = primary(ui, &format!("Review {}", text::photos(undecided)), true).clicked();
    clicked.then_some(Msg::Show(Filter::Only(Bucket::NeedsReview)))
}

/// What is seldom wanted: starting over, and saving a report.
fn asides(ui: &mut egui::Ui) -> impl Iterator<Item = Msg> {
    let back = ui.button(text::BACK).clicked().then_some(Msg::Restart);
    let export = ui.button(text::EXPORT).clicked().then_some(Msg::ExportReport);
    [back, export].into_iter().flatten()
}

fn copy_button(findings: &Findings, main: bool, ui: &mut egui::Ui) -> Vec<Msg> {
    let tally = findings.tally;
    let label = format!("Copy {}", text::photos(tally.copies));
    let some = tally.copies > 0;
    let plain = |ui: &mut egui::Ui| ui.add_enabled(some, egui::Button::new(label.as_str()));
    let button = if main { primary(ui, &label, some) } else { plain(ui) };
    let settled = button.clicked() && tally.undecided == 0;
    let ask = button.clicked().then_some(Msg::AskCommit);
    ask.into_iter().chain(settled.then_some(Msg::Commit)).collect()
}

/// What copying would do, or that there is nothing to copy.
fn outlook(findings: &Findings) -> String {
    let tally = findings.tally;
    if tally.copies == 0 && tally.undecided == 0 {
        return "You already have all of these.".to_owned();
    }
    let into = findings.request.library.display();
    format!("{} into {into}", text::human_bytes(tally.copy_bytes))
}

/// Asked only when copying now would leave undecided photos out.
fn confirm_buttons(findings: &Findings, ui: &mut egui::Ui) -> Vec<Msg> {
    let tally = findings.tally;
    let yes = primary(ui, "Yes, copy", true).clicked().then_some(Msg::Commit);
    let no = ui.button(text::CANCEL).clicked().then_some(Msg::DropCommit);
    let (copies, undecided) = (text::photos(tally.copies), text::count(tally.undecided));
    ui.label(format!("Copy {copies}? {undecided} undecided will be left out."));
    [yes, no].into_iter().flatten().collect()
}
