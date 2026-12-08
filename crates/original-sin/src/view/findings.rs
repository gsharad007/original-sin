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
        (Bucket::NeedsReview, tally.needs_review, "need your call"),
        (Bucket::ToImport, tally.to_import, "to import"),
        (Bucket::AlreadyHave, tally.already_have, "already in your library"),
        (Bucket::Duplicate, tally.duplicates, "copies inside the Takeout"),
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
    for title in ["Status", "Takeout file", "Detail"] {
        header.col(|ui| {
            ui.strong(title);
        });
    }
}

fn table_row(findings: &Findings, mut row: egui_extras::TableRow<'_, '_>) -> Option<Msg> {
    let index = findings.visible[row.index()];
    let judgement = &findings.scan.judgements[index];
    let described = describe(judgement, &findings.actions[index]);
    row.col(|ui| badge(ui, described.label, theme::bucket_color(described.bucket)));
    row.col(|ui| path_label(ui, &judgement.takeout));
    row.col(|ui| {
        ui.label(muted(described.detail));
    });
    row.response().clicked().then(|| Msg::Select(judgement.takeout.clone()))
}

fn commit_bar(findings: &Findings, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut messages = Vec::new();
    ui.horizontal(|ui| {
        if findings.commit == Commit::Idle {
            messages.extend(tally_line(findings, ui));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            messages.extend(commit_buttons(findings, ui));
        });
    });
    messages
}

fn tally_line(findings: &Findings, ui: &mut egui::Ui) -> Option<Msg> {
    let tally = findings.tally;
    ui.label(format!(
        "{} ({}) will be copied",
        text::photos(tally.copies),
        text::human_bytes(tally.copy_bytes)
    ));
    if tally.undecided == 0 {
        return None;
    }
    let warning = format!("{} undecided will be left out", tally.undecided);
    ui.label(RichText::new(warning).color(theme::bucket_color(Bucket::NeedsReview)));
    ui.button(text::REVIEW_NOW).clicked().then_some(Msg::Show(Filter::Only(Bucket::NeedsReview)))
}

fn commit_buttons(findings: &Findings, ui: &mut egui::Ui) -> Vec<Msg> {
    match findings.commit {
        Commit::Idle => idle_buttons(findings.tally.copies > 0, ui),
        Commit::Confirming => confirm_buttons(findings, ui),
    }
}

fn idle_buttons(can_absolve: bool, ui: &mut egui::Ui) -> Vec<Msg> {
    let absolve = primary(ui, text::ABSOLVE, can_absolve).clicked().then_some(Msg::AskCommit);
    let export = ui.button(text::EXPORT).clicked().then_some(Msg::ExportReport);
    let restart = ui.button(text::BACK).clicked().then_some(Msg::Restart);
    [absolve, export, restart].into_iter().flatten().collect()
}

fn confirm_buttons(findings: &Findings, ui: &mut egui::Ui) -> Vec<Msg> {
    let copies = text::photos(findings.tally.copies);
    let yes = primary(ui, "Yes, copy", true).clicked().then_some(Msg::Commit);
    let no = ui.button(text::CANCEL).clicked().then_some(Msg::DropCommit);
    ui.label(format!("Copy {copies} into {}?", findings.request.library.display()));
    [yes, no].into_iter().flatten().collect()
}
