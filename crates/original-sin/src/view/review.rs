use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::load::{SizeHint, TexturePoll};
use eframe::egui::{self, Panel, RichText, ScrollArea, TextureOptions};
use sin_core::{Choice, Facts};

use super::describe::describe;
use super::keys::{here, with_key};
use super::library::fixed::{cell, line};
use super::widgets::{badge, card, muted, path_label, positive, stressed};
use crate::model::{Findings, Msg, Preview, Stance, is_previewable};
use crate::text;
use crate::theme;

const RESERVED_BELOW_IMAGES: f32 = 270.0;

pub(super) fn show(findings: &Findings, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut messages = Vec::new();
    Panel::left("queue").exact_size(300.0).show(ui, |ui| messages.extend(queue(findings, ui)));
    messages.extend(booth(findings, ui));
    messages
}

fn queue(findings: &Findings, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut messages = Vec::new();
    ScrollArea::vertical().show_rows(ui, 26.0, findings.visible.len(), |ui, range| {
        let shown = findings.visible.get(range).unwrap_or_default();
        for (judgement, action) in shown.iter().filter_map(|&index| findings.row(index)) {
            let row = describe(judgement, action, findings.told(&judgement.takeout));
            let name = judgement
                .takeout
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let picked = findings.selected.as_deref() == Some(judgement.takeout.as_path());
            ui.horizontal(|ui| {
                badge(ui, row.label, theme::bucket_color(row.bucket));
                let click = ui.selectable_label(picked, name).clicked();
                messages.extend(click.then(|| Msg::Select(judgement.takeout.clone())));
            });
        }
    });
    messages
}

fn booth(findings: &Findings, ui: &mut egui::Ui) -> Vec<Msg> {
    let Some(path) = findings.selected.clone() else {
        let is_settled = findings.tally.undecided == 0;
        let says = if is_settled { text::ALL_SETTLED } else { text::NONE_LISTED };
        ui.label(RichText::new(says).heading());
        return bulk(findings, ui);
    };
    let mut messages = shortcuts(findings, &path, ui);
    messages.extend(comparison(findings, &path, ui));
    messages.extend(choices(findings, &path, ui));
    messages.extend(bulk(findings, ui));
    messages
}

fn shortcuts(findings: &Findings, path: &Path, ui: &egui::Ui) -> Vec<Msg> {
    let keep = here(ui, "review.keep").then_some(Msg::Decide(Choice::KeepOriginal));
    let import = here(ui, "review.import").then_some(Msg::Decide(Choice::ImportTakeout));
    let skip = here(ui, "review.later").then(|| next(findings, path)).flatten();
    [keep, import, skip].into_iter().flatten().collect()
}

fn next(findings: &Findings, path: &Path) -> Option<Msg> {
    findings.next_pending(Some(path)).map(Msg::Select)
}

fn comparison(findings: &Findings, path: &Path, ui: &mut egui::Ui) -> Vec<Msg> {
    let original = findings.compared_with(path);
    let original = original.as_deref().and_then(|other| compared(findings, path, other));
    let incoming = findings.takeout_facts(path);
    let both = incoming.zip(original.as_ref().map(|(facts, _)| *facts));
    let notes =
        both.map(|(new, old)| notes(new, old, findings.looks.sharpness)).unwrap_or_default();
    let is_poorer = findings.better_than(path).is_some();
    let title = if is_poorer { text::BETTER_ONE } else { text::YOUR_ORIGINAL };
    let height = (ui.available_height() - RESERVED_BELOW_IMAGES).max(120.0);
    ui.columns_const(|[left, right]| {
        let [theirs, mine] = notes;
        let taken = incoming.map(|facts| (facts, Picture::Takeout(&findings.looks.preview, path)));
        side(left, title, original, &mine, height);
        side(right, text::FROM_TAKEOUT, taken, &theirs, height);
    });
    Vec::new()
}

/// What the file in doubt is compared with: a library photo, or a better
/// version of it in the Takeout.
fn compared<'a>(
    findings: &'a Findings,
    path: &Path,
    other: &'a Path,
) -> Option<(&'a Facts, Picture<'a>)> {
    if findings.better_than(path).is_some() {
        return Some((
            findings.takeout_facts(other)?,
            Picture::Takeout(&findings.looks.beside, other),
        ));
    }
    let facts = findings.library_facts(other)?;
    Some((facts, Picture::File(findings.request.library.join(facts.path()))))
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

enum Picture<'a> {
    File(PathBuf),
    Takeout(&'a Preview, &'a Path),
}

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
            match picture {
                Picture::File(full) => file_preview(ui, &full, height),
                Picture::Takeout(preview, path) => takeout_preview(ui, preview, path, height),
            }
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

fn takeout_preview(ui: &mut egui::Ui, preview: &Preview, path: &Path, height: f32) {
    let bounds = egui::vec2(ui.available_width(), height);
    match preview {
        Preview::Ready(of, bytes) if of == path => {
            let uri = format!("bytes://takeout/{}", path.display());
            forget_previous(ui, "takeout", &uri);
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

fn file_preview(ui: &mut egui::Ui, full: &Path, height: f32) {
    if !is_previewable(full) {
        ui.label(muted(text::NO_PREVIEW));
        return;
    }
    let uri = format!("file://{}", full.display().to_string().replace('\\', "/"));
    forget_previous(ui, "original", &uri);
    match ui.ctx().try_load_texture(&uri, TextureOptions::default(), SizeHint::default()) {
        Ok(TexturePoll::Ready { texture }) => {
            let bounds = egui::vec2(ui.available_width(), height);
            ui.add(egui::Image::from_texture(texture).max_size(bounds).corner_radius(8));
        }
        Ok(TexturePoll::Pending { .. }) => {
            ui.spinner();
        }
        Err(_) => {
            ui.label(muted(text::NO_PREVIEW));
        }
    }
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

/// Settling all that are left at once, dim when none are.
fn bulk(findings: &Findings, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.separator();
    let (undecided, richer) = (findings.tally.undecided > 0, findings.richer_pending());
    let same = findings.same_pending();
    let label = format!("{} ({richer})", text::IMPORT_RICHER);
    let kept = format!("{} ({same})", text::KEEP_SAME);
    let buttons = [
        (text::KEEP_ALL, undecided, Msg::DecideAll(Choice::KeepOriginal)),
        (text::IMPORT_ALL, undecided, Msg::DecideAll(Choice::ImportTakeout)),
        (label.as_str(), richer > 0, Msg::ImportAllRicher),
        (kept.as_str(), same > 0, Msg::KeepAllSame),
    ];
    let row = |ui: &mut egui::Ui| {
        let clicked = buttons
            .into_iter()
            .filter(|(label, able, _)| ui.add_enabled(*able, egui::Button::new(*label)).clicked());
        clicked.map(|(.., msg)| msg).collect()
    };
    ui.horizontal_wrapped(row).inner
}

#[cfg(test)]
mod tests {
    use sin_core::{ContentHash, Dimensions, MediaKind};

    use super::*;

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
