//! Going from panel to panel, and about in one with the arrows. A line
//! round the panel says which one has the keys, and one round a thing in
//! it which that is. The photos are the panel there is when no other is.

mod around;
mod outline;

use eframe::egui::{Context, Id, Key, Memory, Rect, Response, Ui, WidgetRect, vec2};

use super::names::Frame;
use super::struck::Struck;
use crate::view::library::fixed::ROW;
use around::{beside, first, inside, is_arrow, is_bar, is_slider, usable};

/// How many frames a list has to be drawn in once it is asked for.
const PATIENCE: u8 = 3;

#[derive(Default)]
pub(super) struct Panels {
    /// The panels of the page as drawn, and whether the photos or the map
    /// fill what they leave.
    drawn: Vec<(Id, Rect)>,
    photos: bool,
    /// The panel that has the keys, if not the photos.
    at: Option<Id>,
    /// What had the keys last in each panel.
    last: Vec<(Id, Id)>,
    /// What the keys went to, until it is in view.
    sought: Option<Id>,
    /// Where the list of collections is, and frames left to go there.
    list: Option<Rect>,
    listing: u8,
    /// A number typed for a slider, and the slider to go back to after.
    exact: Option<Id>,
}

impl Panels {
    pub(super) fn begin(&mut self) {
        self.drawn.clear();
        (self.photos, self.list) = (false, None);
    }

    pub(super) fn drew(&mut self, panel: (Id, Rect)) {
        self.drawn.push(panel);
    }

    /// Where a panel is now.
    fn space(&self, panel: Id) -> Option<Rect> {
        self.drawn.iter().find(|(known, _)| *known == panel).map(|(_, space)| *space)
    }

    pub(super) const fn drew_photos(&mut self) {
        self.photos = true;
    }

    pub(super) const fn drew_list(&mut self, list: Rect) {
        self.list = Some(list);
    }

    pub(super) const fn enter_list(&mut self) {
        self.listing = PATIENCE;
    }

    /// Back to the photos.
    pub(super) const fn leave(&mut self) {
        self.at = None;
    }

    /// Goes so many panels on, over those with nothing to use; past the
    /// last are the photos.
    pub(super) fn turn(&mut self, ctx: &Context, steps: isize) {
        let drawn = self.drawn.iter().rev().copied();
        let used = drawn.filter(|(_, space)| !inside(ctx, *space).is_empty());
        let used = used.map(|(panel, _)| Some(panel));
        let round: Vec<Option<Id>> = std::iter::once(None).chain(used).collect();
        let at = round.iter().position(|panel| *panel == self.at).unwrap_or(0);
        let to = at.saturating_add(round.len()).saturating_add_signed(steps);
        let to = to.checked_rem(round.len()).and_then(|to| round.get(to).copied()).flatten();
        self.enter(ctx, to);
    }

    fn enter(&mut self, ctx: &Context, panel: Option<Id>) {
        self.at = panel;
        match self.entry(ctx, panel) {
            Some(id) => self.go(ctx, id),
            None => release(ctx),
        }
    }

    /// What had the keys last in the panel, or the first thing in it.
    fn entry(&self, ctx: &Context, panel: Option<Id>) -> Option<Id> {
        let there = match panel {
            Some(panel) => self.space(panel).map_or_else(Vec::new, |space| inside(ctx, space)),
            None if self.photos => return None,
            None => self.middle(ctx),
        };
        let last = self.last.iter().find(|(known, _)| Some(*known) == panel).map(|(_, id)| *id);
        let known = there.iter().find(|widget| Some(widget.id) == last);
        known.or_else(|| first(&there)).map(|widget| widget.id)
    }

    /// Gives a thing the keys.
    fn go(&mut self, ctx: &Context, id: Id) {
        ctx.memory_mut(|memory| memory.request_focus(id));
        self.sought = Some(id);
    }

    /// The arrows, and Enter on a slider to type its number.
    pub(super) fn takes(&mut self, key: Struck, ctx: &Context) -> bool {
        let Some(now) = ctx.memory(Memory::focused) else { return self.resumed(key, ctx) };
        let all = self.around(ctx, now);
        let Some(from) = all.iter().find(|widget| widget.id == now) else { return false };
        let (turns, types) = (turns(from, key), key.key == Key::Enter && is_slider(from));
        // WHY: the number of a slider is at its right
        let way = if types { Key::ArrowRight } else { key.key };
        self.exact = types.then_some(now).or(self.exact);
        let to = (turns || types).then(|| beside(&all, from, way)).flatten();
        to.map(|to| self.go(ctx, to)).is_some() || turns
    }

    /// With nothing in hand: back to where the panel was left, or down to
    /// the first slider from the photo.
    fn resumed(&mut self, key: Struck, ctx: &Context) -> bool {
        if self.at.is_some() || !self.photos {
            return is_arrow(key.key) && key.modifiers.is_none() && self.entered(ctx);
        }
        let found = key.bare(Key::ArrowDown).then(|| self.first_slider(ctx)).flatten();
        let Some((panel, slider)) = found else { return false };
        self.at = Some(panel);
        self.go(ctx, slider);
        true
    }

    fn entered(&mut self, ctx: &Context) -> bool {
        self.enter(ctx, self.at);
        ctx.memory(Memory::focused).is_some()
    }

    fn first_slider(&self, ctx: &Context) -> Option<(Id, Id)> {
        let upright = self.drawn.iter().filter(|(_, space)| !is_bar(*space));
        upright.copied().find_map(|(panel, space)| {
            let sliders: Vec<_> = inside(ctx, space).into_iter().filter(is_slider).collect();
            first(&sliders).map(|slider| (panel, slider.id))
        })
    }

    /// The things of the panel that has this one, or of the middle.
    fn around(&self, ctx: &Context, id: Id) -> Vec<WidgetRect> {
        let has = |all: &Vec<WidgetRect>| all.iter().any(|widget| widget.id == id);
        let panels = self.drawn.iter().map(|(_, space)| inside(ctx, *space));
        panels.into_iter().find(has).unwrap_or_else(|| self.middle(ctx))
    }

    fn middle(&self, ctx: &Context) -> Vec<WidgetRect> {
        let mut all = usable(ctx, Frame::Drawn);
        let in_panel = |widget: &WidgetRect| {
            self.drawn.iter().any(|(_, space)| space.contains(widget.interact_rect.center()))
        };
        all.retain(|widget| widget.interact_rect.is_positive() && !in_panel(widget));
        all
    }

    /// Brings what the keys went to into view, once it is drawn here.
    pub(super) fn follow(&mut self, ui: &Ui) {
        let Some(sought) = self.sought else { return };
        let drawn = usable(ui.ctx(), Frame::Drawing);
        let there = drawn.iter().find(|widget| widget.id == sought);
        let there = there.filter(|widget| ui.min_rect().contains(widget.rect.center()));
        if let Some(widget) = there {
            // WHY: a list draws only the rows in view, so the next must come into it too
            ui.scroll_to_rect(widget.rect.expand2(vec2(0.0, ROW)), None);
            self.sought = None;
        }
    }

    pub(super) fn end(&mut self, ctx: &Context) {
        self.listed(ctx);
        let now = ctx.memory(Memory::focused);
        self.typed(now, ctx);
        self.at = self.at.filter(|panel| self.space(*panel).is_some());
        if let Some(there) = self.at.zip(now) {
            self.last.retain(|(known, _)| *known != there.0);
            self.last.push(there);
        }
        self.paint(ctx);
    }

    /// Back to the slider once its number is typed.
    fn typed(&mut self, now: Option<Id>, ctx: &Context) {
        let slider = self.exact.filter(|slider| now != Some(*slider));
        self.exact = slider.filter(|_| now.is_some());
        if let Some(slider) = slider.filter(|_| now.is_none()) {
            self.go(ctx, slider);
        }
    }

    /// Goes to the first row of the list once the list asked for is drawn.
    fn listed(&mut self, ctx: &Context) {
        let Some(left) = self.listing.checked_sub(1) else { return };
        self.listing = left;
        ctx.request_repaint();
        if let Some(list) = self.list.filter(|_| left == 0) {
            self.enter_row(list, ctx);
        }
    }

    fn enter_row(&mut self, list: Rect, ctx: &Context) {
        let holds = |(_, space): &&(Id, Rect)| space.contains(list.center());
        self.at = self.drawn.iter().find(holds).map(|(panel, _)| *panel);
        let mut rows = usable(ctx, Frame::Drawing);
        rows.retain(|row| list.contains(row.interact_rect.center()));
        if let Some(row) = first(&rows) {
            self.go(ctx, row.id);
        }
    }
}

/// Says where a panel was drawn.
pub(crate) fn panel(ui: &Ui, response: &Response) {
    super::tell(ui, |reach| reach.panels.drew((response.id, response.rect)));
}

/// Whether the key is an arrow for going on from here; those along a
/// slider move it instead.
fn turns(from: &WidgetRect, key: Struck) -> bool {
    let along = matches!(key.key, Key::ArrowLeft | Key::ArrowRight);
    is_arrow(key.key) && key.modifiers.is_none() && !(along && is_slider(from))
}

fn release(ctx: &Context) {
    if let Some(id) = ctx.memory(Memory::focused) {
        ctx.memory_mut(|memory| memory.surrender_focus(id));
    }
}
