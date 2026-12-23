//! What there is to use in a panel, and which of it an arrow points to.

use eframe::egui::{Context, Id, Key, Order, Rect, WidgetRect};

use crate::view::library::fixed::BAR;
use crate::view::reach::names::{Frame, LEVEL, widgets};

pub(super) const fn is_arrow(key: Key) -> bool {
    matches!(key, Key::ArrowLeft | Key::ArrowRight | Key::ArrowUp | Key::ArrowDown)
}

pub(super) fn is_bar(panel: Rect) -> bool {
    panel.height() < 2.0 * BAR
}

pub(super) fn is_slider(widget: &WidgetRect) -> bool {
    !widget.sense.senses_click()
}

/// All of the window that can be used now, but not the menus and dialogs
/// over it.
pub(super) fn usable(ctx: &Context, frame: Frame) -> Vec<WidgetRect> {
    let mut all = widgets(ctx, frame, |layer| layer.order == Order::Background);
    all.retain(|widget| widget.enabled);
    all
}

/// What can be used in a panel, scrolled out of view or not.
pub(super) fn inside(ctx: &Context, panel: Rect) -> Vec<WidgetRect> {
    let mut all = usable(ctx, Frame::Drawn);
    all.retain(|widget| {
        let shown = widget.interact_rect;
        let hidden = !is_bar(panel) && panel.x_range().contains(widget.rect.center().x);
        if shown.is_positive() { panel.contains(shown.center()) } else { hidden }
    });
    all
}

/// The topmost, and of those in its row the one furthest left.
pub(super) fn first(all: &[WidgetRect]) -> Option<&WidgetRect> {
    let top = all.iter().map(|widget| widget.rect.center().y).min_by(f32::total_cmp)?;
    let row = all.iter().filter(|widget| widget.rect.center().y < top + LEVEL);
    row.min_by(|a, b| a.rect.left().total_cmp(&b.rect.left()))
}

/// How far on a thing is the way an arrow points, and how far off it.
fn ahead(from: &WidgetRect, widget: &WidgetRect, way: Key) -> (f32, f32) {
    let far = widget.rect.center() - from.rect.center();
    match way {
        Key::ArrowLeft => (-far.x, far.y.abs()),
        Key::ArrowRight => (far.x, far.y.abs()),
        Key::ArrowUp => (-far.y, far.x.abs()),
        _ => (far.y, far.x.abs()),
    }
}

/// The nearest thing the way an arrow points: along the row, or in the
/// next row the one most nearly above or below.
pub(super) fn beside(all: &[WidgetRect], from: &WidgetRect, way: Key) -> Option<Id> {
    let along = matches!(way, Key::ArrowLeft | Key::ArrowRight);
    let least = if along { 1.0 } else { LEVEL };
    let far = all.iter().map(|widget| (ahead(from, widget, way), widget.id));
    let mut far: Vec<_> = far.filter(|((on, _), _)| *on > least).collect();
    far.retain(|((_, off), _)| !along || *off < LEVEL);
    let nearest = far.iter().map(|((on, _), _)| *on).min_by(f32::total_cmp)?;
    far.retain(|((on, _), _)| *on < nearest + least);
    far.into_iter().min_by(|a, b| a.0.1.total_cmp(&b.0.1)).map(|(_, id)| id)
}
