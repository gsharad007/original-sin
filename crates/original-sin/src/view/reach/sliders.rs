//! Up and down go from slider to slider in the panel at the right.

use eframe::egui::{Context, Id, Key, Memory, Order, Response, Ui, WidgetRect};

use super::names::{Frame, widgets};
use super::struck::Struck;
use crate::view::library::fixed::RIGHT;

#[derive(Default)]
pub(super) struct Sliders {
    /// The slider the arrow keys went to, until it is in view.
    sought: Option<Id>,
}

impl Sliders {
    /// Down goes to the next slider, or from none to the first; up goes to
    /// the one before.
    pub(super) fn takes(&mut self, key: Struck, ctx: &Context) -> bool {
        let steps = [(Key::ArrowDown, 1), (Key::ArrowUp, -1)];
        let steps = steps.into_iter().find(|&(way, _)| key.bare(way));
        let slider = steps.and_then(|(_, steps)| beside(ctx, steps));
        if let Some(slider) = slider {
            ctx.memory_mut(|memory| memory.request_focus(slider));
            self.sought = Some(slider);
        }
        slider.is_some()
    }
}

/// The slider so many places on from the one that has the keyboard, or the
/// topmost when nothing has; none while anything else has.
fn beside(ctx: &Context, steps: isize) -> Option<Id> {
    let sliders = all(ctx);
    let Some(now) = ctx.memory(Memory::focused) else {
        return sliders.first().filter(|_| steps > 0).map(|slider| slider.id);
    };
    let at = sliders.iter().position(|slider| slider.id == now)?;
    let last = sliders.len().saturating_sub(1);
    sliders.get(at.saturating_add_signed(steps).min(last)).map(|slider| slider.id)
}

/// The sliders of the panel, from the top.
fn all(ctx: &Context) -> Vec<WidgetRect> {
    let side = ctx.content_rect().right() - RIGHT;
    let mut sliders = widgets(ctx, Frame::Drawn, |layer| layer.order == Order::Background);
    sliders.retain(|slider| slider.enabled && !slider.sense.senses_click());
    sliders.retain(|slider| slider.rect.center().x > side);
    sliders.sort_by(|a, b| a.rect.top().total_cmp(&b.rect.top()));
    sliders
}

/// Brings a slider that the arrow keys went to into view.
pub(crate) fn follow_slider(ui: &Ui, slider: &Response) {
    let mut sought = None;
    let id = slider.id;
    super::tell(ui, |reach| sought = reach.sliders.sought.take_if(|sought| *sought == id));
    if sought.is_some() {
        slider.scroll_to_me(None);
    }
}
