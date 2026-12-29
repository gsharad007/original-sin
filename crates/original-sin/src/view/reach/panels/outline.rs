//! The lines round the panel that has the keys, and round what in it does.

use eframe::egui::{Color32, Context, Id, LayerId, Memory, Order, Rect, Stroke, StrokeKind};

use super::Panels;
use super::around::usable;
use crate::theme;
use crate::view::reach::names::Frame;

impl Panels {
    pub(super) fn paint(&self, ctx: &Context) {
        let painter = ctx.layer_painter(LayerId::new(Order::Middle, Id::unique("panels")));
        let around = |space: Rect, line: (f32, Color32)| {
            painter.rect_stroke(space, 4.0, Stroke::from(line), StrokeKind::Inside);
        };
        let panel =
            self.at.and_then(|panel| self.space(panel)).map(|panel| (panel, (2.0, theme::ACCENT)));
        let thing = self.in_hand(ctx).map(|space| (space.expand(1.0), (1.5, Color32::WHITE)));
        for (space, line) in panel.into_iter().chain(thing) {
            around(space, line);
        }
    }

    /// Where the thing is that has the keys, if they were what went there.
    fn in_hand(&self, ctx: &Context) -> Option<Rect> {
        let by_keys = self.at.is_some() || !self.photos;
        let now = ctx.memory(Memory::focused).filter(|_| by_keys && !super::super::typing(ctx))?;
        let there = usable(ctx, Frame::Drawing).into_iter().find(|widget| widget.id == now)?;
        Some(there.interact_rect).filter(Rect::is_positive)
    }
}
