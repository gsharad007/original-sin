use eframe::egui::{self, CursorIcon, Id, Panel, RichText, Sense};
use egui_extras::{Column, TableBuilder};

mod asking;

use asking::{asked, outlook};

use super::describe::describe;
use super::widgets::{badge, card, muted, path_label, plain, primary};
use super::{narrow, review};
use crate::model::{Bucket, Filter, Findings, Msg};
use crate::text;
use crate::theme;

pub(super) fn show(findings: &Findings, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut messages = Vec::new();
    Panel::bottom("commit")
        .resizable(false)
        .show(ui, |ui| messages.extend(commit_bar(findings, ui)));
    messages.extend(asked(findings, ui));
    messages.extend(summary(findings, ui));
    if findings.filter == Filter::Only(Bucket::NeedsReview) {
        messages.extend(review::show(findings, ui));
    } else {
        messages.extend(narrow::show(findings, ui));
        messages.extend(table(findings, ui));
    }
    messages
}

fn summary(findings: &Findings, ui: &mut egui::Ui) -> Vec<Msg> {
    let tally = findings.tally;
    let cards = Bucket::ALL.map(|bucket| match bucket {
        Bucket::NeedsReview => (bucket, tally.needs_review, "for you to decide"),
        Bucket::ToImport => (bucket, tally.to_import, "new"),
        Bucket::AlreadyHave => (bucket, tally.already_have, "already in your library"),
        Bucket::Duplicate => (bucket, tally.duplicates, "repeated in the import"),
    });
    let mut messages = Vec::new();
    ui.columns(cards.len(), |columns| {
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
        ui.label(RichText::new(count.to_string()).size(22.0).strong().color(color));
        ui.label(muted(caption));
    });
    let click = shown.response.interact(Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    let target = if selected { Filter::Everything } else { Filter::Only(bucket) };
    click.clicked().then_some(Msg::Show(target))
}

fn table(findings: &Findings, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut messages = Vec::new();
    following(findings, ui)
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

/// The table, moved only when another file is picked, so as to show it.
fn following<'a>(findings: &Findings, ui: &'a mut egui::Ui) -> TableBuilder<'a> {
    let row = findings.selected.as_deref().and_then(|path| findings.row_of(path));
    let moved = moved_to("picked-row", row, ui);
    let table = TableBuilder::new(ui);
    if let Some(row) = moved { table.scroll_to_row(row, None) } else { table }
}

/// The picked row of the list called `list`, if it is another than in the
/// last frame.
pub(super) fn moved_to(list: &str, row: Option<usize>, ui: &egui::Ui) -> Option<usize> {
    let kept = Id::unique(list);
    let before: Option<Option<usize>> = ui.data(|data| data.get_temp(kept));
    ui.data_mut(|data| data.insert_temp(kept, row));
    row.filter(|_| before != Some(row))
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
    let described = describe(judgement, action, findings.told(&judgement.takeout));
    row.set_selected(findings.is_picked(&judgement.takeout));
    row.col(|ui| badge(ui, described.label, theme::bucket_color(described.bucket)));
    row.col(|ui| path_label(ui, &judgement.takeout));
    row.col(|ui| {
        ui.label(muted(described.detail));
    });
    row.response().clicked().then(|| Msg::Select(judgement.takeout.clone()))
}

/// The buttons, each always in its place, the likeliest one stressed:
/// settling the doubts while there are any, else copying.
fn commit_bar(findings: &Findings, ui: &mut egui::Ui) -> Vec<Msg> {
    let buttons = |ui: &mut egui::Ui| {
        let doubts = findings.tally.undecided > 0;
        let copy = copy_button(findings, !doubts, ui);
        let review = review_button(findings, doubts, ui);
        let asides = asides(ui);
        ui.add(egui::Label::new(muted(outlook(findings))).truncate());
        copy.into_iter().chain(review).chain(asides).collect()
    };
    let size = egui::vec2(ui.available_width(), 32.0);
    ui.allocate_ui_with_layout(size, egui::Layout::right_to_left(egui::Align::Center), buttons)
        .inner
}

fn review_button(findings: &Findings, main: bool, ui: &mut egui::Ui) -> Option<Msg> {
    let reviewing = findings.filter == Filter::Only(Bucket::NeedsReview);
    let label = match findings.tally.undecided {
        0 => "Nothing to review".to_owned(),
        undecided => format!("Review {}", text::photos(undecided)),
    };
    let show = if main && !reviewing { primary } else { plain };
    let clicked = show(ui, &label, main && !reviewing).clicked();
    clicked.then_some(Msg::Show(Filter::Only(Bucket::NeedsReview)))
}

/// What is seldom wanted: starting over, and saving a report.
fn asides(ui: &mut egui::Ui) -> impl Iterator<Item = Msg> + use<> {
    let back = ui.button(text::BACK).clicked().then_some(Msg::Restart);
    let export = ui.button(text::EXPORT).clicked().then_some(Msg::ExportReport);
    [back, export].into_iter().flatten()
}

fn copy_button(findings: &Findings, main: bool, ui: &mut egui::Ui) -> Option<Msg> {
    let tally = findings.tally;
    let label = match tally.copies {
        0 if tally.brings.any() => "Add details".to_owned(),
        copies => format!("Copy {}", text::photos(copies)),
    };
    let show = if main { primary } else { plain };
    let clicked = show(ui, &label, tally.anything()).clicked();
    clicked.then_some(Msg::AskCommit)
}
