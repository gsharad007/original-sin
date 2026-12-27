//! Newer versions: whether to tell of them, and the button that does.

use eframe::egui::{self, RichText};

use super::super::library::muted;
use crate::app::Msg;
use crate::app::updates::{self, Step, Updates, Way};
use crate::theme;

/// This version, and whether to say when a newer one is out, unless an app
/// store does.
pub(super) fn setting(updates: &Updates, ui: &mut egui::Ui) -> Option<Msg> {
    ui.label(format!("Version {}", updates::VERSION));
    if updates.way == Way::Store {
        ui.label(muted("Newer versions come with your app store's updates."));
        return None;
    }
    let mut check = updates.check;
    let changed = ui.checkbox(&mut check, "Tell me when a newer version is out").changed();
    ui.label(muted("Asks GitHub once as the app opens. Nothing is installed by itself."));
    changed.then(|| updates::Msg::Check(check).into())
}

/// A newer version, when one is out: a button that fetches it, or opens its
/// download page. It stays the same size as the version is fetched.
pub(super) fn button(updates: &Updates, ui: &mut egui::Ui) -> Option<Msg> {
    let version = &updates.newer.as_ref()?.version;
    let (before, after, hint) = words(updates);
    let label =
        RichText::new(format!("{before} {version} {after}").trim_end()).color(theme::ACCENT);
    let button = egui::Button::new(label).min_size(egui::vec2(160.0, 0.0));
    let is_able = matches!(updates.step, Step::Told | Step::Failed);
    let button = ui.add_enabled(is_able, button).on_hover_text(hint).on_disabled_hover_text(hint);
    button.clicked().then(|| updates::Msg::Open.into())
}

/// What the button says before and after the version, and when pointed at.
const fn words(updates: &Updates) -> (&str, &str, &str) {
    match (updates.step, updates.way) {
        (Step::Told, Way::InPlace) => ("Version", "is out", "Downloads it, to install once closed"),
        (Step::Told, _) => ("Version", "is out", "Opens its download page"),
        (Step::Fetching, _) => ("Getting version", "", "You can go on working"),
        (Step::Ready, _) => ("Version", "is ready", "Installs once every window is closed"),
        (Step::Failed, _) => ("Version", "failed", "Not downloaded. Opens its page"),
    }
}
