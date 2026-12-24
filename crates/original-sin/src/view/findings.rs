use eframe::egui::{self, CursorIcon, Id, Modal, Panel, RichText, Sense};
use egui_extras::{Column, TableBuilder};

use super::describe::describe;
use super::review;
use super::widgets::{badge, card, muted, path_label, plain, primary};
use crate::model::{Bucket, Commit, Filter, Findings, Msg};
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

/// What copying would do, or that there is nothing to copy.
fn outlook(findings: &Findings) -> String {
    let tally = findings.tally;
    let brings = text::brings(tally.brings);
    if tally.copies == 0 && tally.undecided == 0 {
        return nothing_new(brings);
    }
    let with = brings.map(|brings| format!(" with {brings},")).unwrap_or_default();
    let into = findings.request.library.display();
    format!("{}{with} into {into}", text::human_bytes(tally.copy_bytes))
}

/// What to say when every photo is in the library already.
fn nothing_new(brings: Option<String>) -> String {
    brings.map_or_else(
        || "You already have all of these.".to_owned(),
        |brings| format!("Adds {brings} to photos you already have."),
    )
}

fn question(copies: usize, undecided: usize) -> String {
    let left_out = format!(" {} undecided will be left out.", text::count(undecided));
    let left_out = if undecided > 0 { left_out.as_str() } else { "" };
    match copies {
        0 => format!("Add these details?{left_out}"),
        copies => format!("Copy {}?{left_out}", text::photos(copies)),
    }
}

const fn agreed(copies: usize) -> &'static str {
    if copies == 0 { "Yes, add" } else { "Yes, copy" }
}

/// Asked over the page before every copy, saying what it would leave out.
fn asked(findings: &Findings, ui: &egui::Ui) -> Vec<Msg> {
    if findings.commit != Commit::Confirming {
        return Vec::new();
    }
    let tally = findings.tally;
    let shown = Modal::new(Id::unique("confirm-copy")).show(ui.ctx(), |ui| {
        ui.label(RichText::new(question(tally.copies, tally.undecided)).strong());
        ui.label(muted(outlook(findings)));
        ui.horizontal(|ui| {
            let yes = primary(ui, agreed(tally.copies), true).clicked().then_some(Msg::Commit);
            let no = plain(ui, text::CANCEL, true).clicked().then_some(Msg::DropCommit);
            yes.or(no)
        })
        .inner
    });
    let closed = shown.should_close().then_some(Msg::DropCommit);
    shown.inner.or(closed).into_iter().collect()
}
