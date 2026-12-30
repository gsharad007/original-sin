use std::path::Path;
use std::sync::Arc;

use eframe::egui::{self, Panel, RichText, ScrollArea};
use sin_cast::NearestFrom;
use sin_core::{Action, Choice, Facts, Judgement};

use super::describe::describe;
use super::findings::moved_to;
use super::keys::{here, with_key};
use super::library::fixed::{cell, line};
use super::narrow::beside;
use super::widgets::{badge, card, muted, path_label, positive, stressed};
use crate::model::{Findings, Msg, Preview, Stance, is_drawn_as_it_is};
use crate::text;
use crate::theme;

const RESERVED_BELOW_IMAGES: f32 = 294.0;
const QUEUED: f32 = 26.0;

pub(super) fn show(findings: &Findings, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut messages = Vec::new();
    Panel::left("queue").exact_size(300.0).show(ui, |ui| messages.extend(queue(findings, ui)));
    messages.extend(booth(findings, ui));
    messages
}

fn queue(findings: &Findings, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut messages = Vec::new();
    let row = findings.selected.as_deref().and_then(|path| findings.row_of(path));
    let moved = moved_to("queued-row", row, ui);
    ScrollArea::vertical().show_rows(ui, QUEUED, findings.visible.len(), |ui, range| {
        follow(moved, range.start, ui);
        let shown = findings.visible.get(range).unwrap_or_default();
        let rows = shown.iter().filter_map(|&index| findings.row(index));
        messages.extend(rows.filter_map(|row| queued(findings, row, ui)));
    });
    messages
}

/// A photo in the queue, with what is to be done with it.
fn queued(
    findings: &Findings,
    (judgement, action): (&Judgement, &Action),
    ui: &mut egui::Ui,
) -> Option<Msg> {
    let row = describe(judgement, action, findings.told(&judgement.takeout));
    let name = judgement.takeout.file_name().unwrap_or_default().to_string_lossy();
    let picked = findings.selected.as_deref() == Some(judgement.takeout.as_path());
    let clicked = ui.horizontal(|ui| {
        badge(ui, row.label, theme::bucket_color(row.bucket));
        ui.selectable_label(picked, name).clicked()
    });
    clicked.inner.then(|| Msg::Select(judgement.takeout.clone()))
}

/// Brings the row just picked into view, whether or not it is drawn.
fn follow(moved: Option<usize>, first: usize, ui: &egui::Ui) {
    let Some(row) = moved else { return };
    ui.scroll_to_rect(place((row, first), ui.max_rect(), ui.spacing().item_spacing.y), None);
}

/// Where a row is, or would be, among those drawn from the `first` on, which
/// are this far apart.
fn place((row, first): (usize, usize), drawn: egui::Rect, gap: f32) -> egui::Rect {
    let below = f32::nearest_from(row) - f32::nearest_from(first);
    let top = below.mul_add(QUEUED + gap, drawn.top());
    egui::Rect::from_x_y_ranges(drawn.x_range(), top..=top + QUEUED)
}

fn booth(findings: &Findings, ui: &mut egui::Ui) -> Vec<Msg> {
    let Some(path) = findings.selected.clone() else {
        let is_settled = findings.tally.undecided == 0;
        let says = if is_settled { text::ALL_SETTLED } else { text::NONE_LISTED };
        ui.label(RichText::new(says).heading());
        return beside(findings, ui).into_iter().chain(bulk(findings, ui)).collect();
    };
    let mut messages = shortcuts(findings, &path, ui);
    messages.extend(comparison(findings, &path, ui));
    line(ui, ui.available_width(), RichText::new(why(findings, &path)).strong());
    messages.extend(choices(findings, &path, ui));
    messages.extend(bulk(findings, ui));
    messages
}

/// Why the photo is up for a decision, as the table says it.
fn why(findings: &Findings, path: &Path) -> String {
    let row = findings.position(path).and_then(|at| findings.row(at));
    let row = row.map(|(judgement, action)| describe(judgement, action, findings.told(path)));
    row.map(|row| format!("Why it is in doubt: {}.", row.detail)).unwrap_or_default()
}

fn shortcuts(findings: &Findings, path: &Path, ui: &egui::Ui) -> Vec<Msg> {
    let keep = here(ui, "review.keep").then_some(Msg::Decide(Choice::KeepOriginal));
    let import = here(ui, "review.import").then_some(Msg::Decide(Choice::ImportTakeout));
    let skip = here(ui, "review.later").then(|| next(findings, path)).flatten();
    [keep, import, skip].into_iter().flatten().chain(beside(findings, ui)).collect()
}

fn next(findings: &Findings, path: &Path) -> Option<Msg> {
    findings.next_pending(Some(path)).map(Msg::Select)
}

fn comparison(findings: &Findings, path: &Path, ui: &mut egui::Ui) -> Vec<Msg> {
    let (original, other) = (compared(findings, path), findings.beside(path));
    let incoming = findings.takeout_facts(path);
    let both = incoming.zip(original);
    let notes =
        both.map(|(new, old)| notes(new, old, findings.looks.sharpness)).unwrap_or_default();
    let is_poorer = findings.better_than(path).is_some();
    let title = if is_poorer { text::BETTER_ONE } else { text::YOUR_ORIGINAL };
    let height = (ui.available_height() - RESERVED_BELOW_IMAGES).max(120.0);
    ui.columns_const(|[left, right]| {
        let [theirs, mine] = notes;
        let taken = incoming.map(|facts| (facts, (&findings.looks.preview, path)));
        let known = original.zip(other.as_deref());
        let known = known.map(|(facts, path)| (facts, (&findings.looks.beside, path)));
        side(left, title, known, &mine, height);
        side(right, text::FROM_TAKEOUT, taken, &theirs, height);
    });
    Vec::new()
}

/// What the file in doubt is compared with: a library photo, or a better
/// version of it in the Takeout.
fn compared<'a>(findings: &'a Findings, path: &Path) -> Option<&'a Facts> {
    findings.better_than(path).map_or_else(
        || findings.library_facts(&findings.compared_with(path)?),
        |better| findings.takeout_facts(&better),
    )
}

/// What the new copy has over the original, and what the original has over
/// it, or that it was thrown away.
fn notes(incoming: &Facts, original: &Facts, sharpness: Option<[u16; 2]>) -> [String; 2] {
    let [new, old] = sharpness.unwrap_or_default();
    let over = |one: &Facts, other: &Facts, (sharp, less): (u16, u16)| {
        let sharper = text::is_sharper(sharp.into(), less.into()).then_some("sharper");
        known_of(one, other).chain(sharper).collect::<Vec<_>>().join(", ")
    };
    [over(incoming, original, (new, old)), over(original, incoming, (old, new))]
}

/// What is known of one photo beside another without looking at them.
fn known_of(one: &Facts, other: &Facts) -> impl Iterator<Item = &'static str> {
    let thrown = one.is_trashed().then_some("thrown away");
    let edited = (one.is_edited() && !other.is_edited()).then_some("edited");
    let merits = one.merits_over(other).into_iter().map(sin_core::Merit::words);
    thrown.into_iter().chain(merits).chain(edited)
}

/// A file's preview, once it is of that file, and the file.
type Picture<'a> = (&'a Preview, &'a Path);

fn side(
    ui: &mut egui::Ui,
    title: &str,
    shown: Option<(&Facts, Picture<'_>)>,
    note: &str,
    height: f32,
) {
    card(ui, None, |ui| {
        ui.label(RichText::new(title).strong());
        let Some((facts, picture)) = shown else { return };
        // WHY: as high before the picture is there as after, so that nothing below moves
        ui.allocate_ui(egui::vec2(ui.available_width(), height), |ui| {
            ui.set_min_size(egui::vec2(ui.available_width(), height));
            previewed(ui, title, picture, height);
        });
        path_label(ui, facts.path());
        line(ui, ui.available_width(), muted(facts_line(facts)));
        cell(ui, ui.available_width(), |ui| noted(ui, note));
    });
}

fn noted(ui: &mut egui::Ui, note: &str) {
    if !note.is_empty() {
        badge(ui, note, theme::ACCENT);
    }
}

fn previewed(ui: &mut egui::Ui, slot: &str, (preview, path): Picture<'_>, height: f32) {
    let bounds = egui::vec2(ui.available_width(), height);
    match preview {
        Preview::Ready(of, bytes) if of == path => {
            // WHY: the window tells how to draw it by its ending, and what it cannot draw is a JPEG
            let ending = if is_drawn_as_it_is(path) { "" } else { ".jpg" };
            let uri = format!("bytes://{}{ending}", path.display());
            forget_previous(ui, slot, &uri);
            let image = egui::Image::from_bytes(uri, egui::load::Bytes::Shared(Arc::clone(bytes)));
            ui.add(image.max_size(bounds).corner_radius(8));
        }
        Preview::Loading(of) if of == path => {
            ui.spinner();
        }
        _ => {
            ui.label(muted(text::NO_PREVIEW));
        }
    }
}

fn forget_previous(ui: &egui::Ui, slot: &str, uri: &str) {
    let key = ui.make_persistent_id(("preview", slot));
    let previous: Option<String> = ui.data_mut(|data| data.get_temp(key));
    if let Some(old) = previous.filter(|old| old != uri) {
        ui.ctx().forget_image(&old);
    }
    ui.data_mut(|data| data.insert_temp(key, uri.to_owned()));
}

fn facts_line(facts: &Facts) -> String {
    let size = facts.shape.map(|s| format!("{} x {}", s.width(), s.height()));
    let source = text::date_source(facts.dated());
    let taken = facts.local.or_else(|| facts.stamp().and_then(sin_engine::clock_here));
    let taken = taken.map(|taken| format!("{taken} ({source})"));
    let camera = facts.camera.as_ref().map(|c| c.name().to_owned());
    let known = [size, Some(text::human_bytes(facts.bytes)), taken, camera].into_iter().flatten();
    known.collect::<Vec<_>>().join("  |  ")
}

fn choices(findings: &Findings, path: &Path, ui: &mut egui::Ui) -> Vec<Msg> {
    let keep = with_key(ui, text::KEEP_ORIGINAL, "review.keep");
    let import = with_key(ui, text::IMPORT_THIS, "review.import");
    let skip = with_key(ui, text::SKIP_FOR_NOW, "review.later");
    let shown = ui.horizontal(|ui| {
        let keep = stressed(ui, &keep, true).clicked().then_some(Choice::KeepOriginal);
        let import = positive(ui, &import).clicked().then_some(Choice::ImportTakeout);
        let skipped = ui.button(skip).clicked().then(|| next(findings, path)).flatten();
        [keep, import].into_iter().flatten().map(Msg::Decide).chain(skipped).collect()
    });
    let decided = stance_of(findings, path).is_some_and(|stance| stance != Stance::Pending);
    let says = if decided { "Decided. Choose again to change your mind." } else { "" };
    line(ui, ui.available_width(), muted(says));
    shown.inner
}

fn stance_of(findings: &Findings, path: &Path) -> Option<Stance> {
    findings.actions.get(findings.position(path)?).map(Stance::of)
}

/// Settling many of those left at once, each with how many: the choices
/// that go by what is known of a photo first. Dim when there are none.
fn bulk(findings: &Findings, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.separator();
    let all = findings.tally.undecided;
    let buttons = [
        (text::IMPORT_RICHER, findings.richer_pending(), Msg::ImportAllRicher),
        (text::KEEP_SAME, findings.same_pending(), Msg::KeepAllSame),
        (text::KEEP_ALL, all, Msg::DecideAll(Choice::KeepOriginal)),
        (text::IMPORT_ALL, all, Msg::DecideAll(Choice::ImportTakeout)),
    ];
    let row = |ui: &mut egui::Ui| {
        let clicked = buttons.into_iter().filter(|(label, count, _)| {
            let label = format!("{label} ({})", text::count(*count));
            ui.add_enabled(*count > 0, egui::Button::new(label)).clicked()
        });
        clicked.map(|(.., msg)| msg).collect()
    };
    ui.horizontal_wrapped(row).inner
}

#[cfg(test)]
mod tests {
    use sin_core::{ContentHash, Dimensions, MediaKind};

    use super::*;

    #[test]
    fn a_row_is_found_above_and_below_those_drawn() {
        let drawn = egui::Rect::from_min_max(egui::pos2(5.0, 10.0), egui::pos2(90.0, 70.0));
        let found = [5, 2, 1].map(|row| place((row, 2), drawn, 3.0));
        let tops = [3.0, 0.0, -1.0].map(|below: f32| below.mul_add(QUEUED + 3.0, 10.0));
        assert_eq!(found.map(|rect| rect.top()), tops);
        assert!(found.iter().all(|rect| (rect.height() - QUEUED).abs() < 0.01));
        assert_eq!(found.map(|rect| (rect.left(), rect.right())), [(5.0, 90.0); 3]);
    }

    fn shot(path: &str, width: u32) -> Facts {
        let content = ContentHash::from_bytes([1; 32]);
        let shape = Dimensions::try_new(width, 100);
        Facts { shape, bytes: 1000, ..Facts::bare(path.into(), MediaKind::Photo, content) }
    }

    #[test]
    fn each_side_says_what_it_has_over_the_other_and_whether_it_was_thrown_away() {
        let (large, small) = (shot("t/a.jpg", 200), shot("lib/.trashed-1744119046-a.jpg", 100));
        assert_eq!(notes(&large, &small, None), ["more pixels", "thrown away"]);
        let measured = notes(&small, &large, Some([500, 10]));
        assert_eq!(measured, ["thrown away, sharper", "more pixels"]);
    }

    #[test]
    fn an_edited_version_says_so_only_beside_one_that_is_not() {
        let (edited, plain) = (shot("t/a-edited.jpg", 100), shot("t/a.jpg", 100));
        assert_eq!(notes(&edited, &plain, None), ["edited", ""]);
        assert_eq!(notes(&edited, &edited, None), ["", ""]);
    }

    #[test]
    fn a_file_is_told_of_by_its_size_date_and_camera() {
        let camera = sin_core::Camera::parse("Pixel 7");
        let local = sin_core::LocalSecond::parse_exif("2024:03:15 10:20:30");
        let said = facts_line(&Facts { camera, local, ..shot("a.jpg", 200) });
        for part in ["200 x 100  |  ", "2024-03-15 10:20:30", "  |  Pixel 7"] {
            assert!(said.contains(part), "{said}");
        }
    }
}
