//! The letters of everything that can be clicked, by where it stands: the
//! first says which bar or panel, the second which thing in it. What cannot
//! be used now keeps its letters for when it can.

use std::collections::HashSet;

use eframe::egui::{
    Align2, Color32, Context, FontId, Id, LayerId, Order, Painter, Pos2, Rect, WidgetRect, vec2,
};

use crate::theme;
use crate::view::library::fixed::{BAR, LEFT, RIGHT};

const LETTERS: &str = "asdfghjklqwertyuiopzxcvbnm";
/// How far apart, down the window, two things of one row may be.
pub(super) const LEVEL: f32 = 8.0;

/// The first letters of the bars and panels: a second one for each 26
/// things more.
const TOP: &str = "ty";
const HEADING: &str = "hn";
const FOOT: &str = "bv";
const STATUS: &str = "s";
const COLLECTIONS: &str = "lkjo";
const DETAILS: &str = "rewq";
const MIDDLE: &str = "muip";
const PLACES: [&str; 7] = [TOP, HEADING, FOOT, STATUS, COLLECTIONS, DETAILS, MIDDLE];

#[derive(Clone, Debug)]
pub(super) struct Target {
    pub id: Id,
    pub name: String,
    pub space: Rect,
    /// Whether it is typed in or dragged rather than clicked.
    pub held: bool,
}

/// What can be clicked or typed in, seen or not.
fn usable(widget: &WidgetRect) -> bool {
    let senses = widget.sense;
    senses.is_focusable() && (senses.senses_click() || senses.senses_drag())
}

const fn over(layer: LayerId) -> bool {
    matches!(layer.order, Order::Middle | Order::Foreground)
}

/// The frame to look at: while keys come in, the last one is all there is.
#[derive(Clone, Copy)]
pub(super) enum Frame {
    Drawn,
    Drawing,
}

/// Everything usable in the layers `wanted`.
pub(super) fn widgets(
    ctx: &Context,
    frame: Frame,
    wanted: impl Fn(LayerId) -> bool,
) -> Vec<WidgetRect> {
    ctx.viewport(|view| {
        let pass = match frame {
            Frame::Drawn => &view.prev_pass,
            Frame::Drawing => &view.this_pass,
        };
        let layers = pass.widgets.layers().filter(|(layer, _)| wanted(**layer));
        layers.flat_map(|(_, there)| there.iter().copied().filter(usable)).collect()
    })
}

/// What can be used in the menus and dialogs open over the window.
pub(super) fn above(ctx: &Context, frame: Frame) -> HashSet<Id> {
    let there = widgets(ctx, frame, over).into_iter();
    there.filter(|widget| widget.enabled).map(|widget| widget.id).collect()
}

/// All that can be used now, with its letters: only what is in a menu or
/// dialog while one is open.
pub(super) fn targets(ctx: &Context, late: &[Rect]) -> Vec<Target> {
    let menus = widgets(ctx, Frame::Drawing, over);
    let open = menus.iter().any(|widget| widget.enabled);
    let named = if open { numbered(menus, late) } else { placed(ctx, late) };
    let shown = |widget: &WidgetRect| widget.enabled && widget.interact_rect.is_positive();
    named.into_iter().filter(|(widget, _)| shown(widget)).map(target).collect()
}

/// The things of a menu or dialog: a letter each, or two if they are many.
fn numbered(menus: Vec<WidgetRect>, late: &[Rect]) -> Vec<(WidgetRect, String)> {
    let many = menus.len() > LETTERS.len();
    lettered(menus, late, |at| if many { pair(LETTERS, at) } else { nth(at) })
}

fn target((widget, name): (WidgetRect, String)) -> Target {
    let held = widget.sense.senses_drag();
    Target { id: widget.id, name, space: widget.interact_rect, held }
}

/// The window's own things, by the bar or panel each is in.
fn placed(ctx: &Context, late: &[Rect]) -> Vec<(WidgetRect, String)> {
    let window = ctx.content_rect();
    let all = widgets(ctx, Frame::Drawing, |layer| layer.order == Order::Background);
    let there = |place| all.iter().copied().filter(move |w| place_of(w.rect, window) == place);
    let named = |place: &'static str| lettered(there(place).collect(), late, |at| pair(place, at));
    PLACES.into_iter().flat_map(named).collect()
}

/// The first letters of what stands here.
fn place_of(space: Rect, window: Rect) -> &'static str {
    let (at, bar) = (space.center(), BAR + 4.0);
    let (down, up) = (at.y - window.top(), window.bottom() - at.y);
    let bars = [(down < bar, TOP), (down < 2.0 * bar, HEADING), (up < bar, STATUS)];
    let (left, right) = (at.x < window.left() + LEFT, at.x > window.right() - RIGHT);
    let sides = [(up < 2.0 * bar, FOOT), (left, COLLECTIONS), (right, DETAILS)];
    bars.into_iter().chain(sides).find(|(here, _)| *here).map_or(MIDDLE, |(_, place)| place)
}

fn nth_of(letters: &str, at: usize) -> Option<char> {
    letters.chars().nth(at)
}

fn nth(at: usize) -> Option<String> {
    nth_of(LETTERS, at).map(String::from)
}

/// The first of these letters with each second one, then the next.
fn pair(firsts: &str, at: usize) -> Option<String> {
    let first = nth_of(firsts, at / LETTERS.len())?;
    Some(format!("{first}{}", nth_of(LETTERS, at % LETTERS.len())?))
}

/// Names things row by row from the left, those that come and go last.
fn lettered(
    all: Vec<WidgetRect>,
    late: &[Rect],
    name: impl Fn(usize) -> Option<String>,
) -> Vec<(WidgetRect, String)> {
    let mut rows = rows(all);
    rows.sort_by(|(a, one), (b, other)| {
        let sides = (comes_and_goes(one, late), comes_and_goes(other, late));
        let across = one.rect.left().total_cmp(&other.rect.left());
        sides.0.cmp(&sides.1).then(a.total_cmp(b)).then(across)
    });
    let named = rows.into_iter().enumerate();
    named.filter_map(|(at, (_, widget))| Some((widget, name(at)?))).collect()
}

fn comes_and_goes(widget: &WidgetRect, late: &[Rect]) -> bool {
    let space = widget.interact_rect;
    !space.is_positive() || late.iter().any(|late| late.contains(space.center()))
}

/// Each thing with the height of its row: that of the row's first.
fn rows(mut all: Vec<WidgetRect>) -> Vec<(f32, WidgetRect)> {
    all.sort_by(|a, b| a.rect.center().y.total_cmp(&b.rect.center().y));
    let mut row = f32::NEG_INFINITY;
    let placed = all.into_iter().map(|widget| {
        let y = widget.rect.center().y;
        row = if y - row < LEVEL { row } else { y };
        (row, widget)
    });
    placed.collect()
}

/// Draws the letters over what they click, those already typed left out.
pub(super) fn paint(ctx: &Context, targets: &[Target], typed: &str) {
    let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::unique("reach")));
    for target in targets {
        if let Some(rest) = target.name.strip_prefix(typed) {
            tag(&painter, target.space.left_top() + vec2(1.0, 1.0), rest);
        }
    }
}

fn tag(painter: &Painter, at: Pos2, letters: &str) {
    let font = FontId::monospace(11.0);
    let words = painter.layout_no_wrap(letters.to_uppercase(), font, Color32::BLACK);
    let tag = Align2::LEFT_TOP.anchor_size(at, words.size() + vec2(4.0, 0.0));
    painter.rect_filled(tag, 3.0, theme::LETTERS);
    painter.galley(tag.min + vec2(2.0, 0.0), words, Color32::BLACK);
}
