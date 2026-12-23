//! A card in one fixed place, over the bar at the foot: what can follow the
//! keys pressed so far once they are paused on, or the slider held.

use std::time::Duration;

use eframe::egui::{
    Align2, Color32, Context, FontId, Id, LayerId, Order, Painter, Pos2, Rect, StrokeKind, Ui,
    Vec2, pos2, vec2,
};

use super::{board, follows, keymap};
use crate::theme;
use crate::view::commands::{self, Place, shown};
use crate::view::library::fixed::BAR;

/// How long a sequence is paused on before what can follow is shown.
const PAUSE: f64 = 0.4;
const COLUMNS: usize = 3;
const COLUMN: f32 = 210.0;
const LINE: f32 = 17.0;
const EDGE: f32 = 10.0;

pub(super) fn show(places: &[Place], ui: &Ui) {
    let ctx = ui.ctx();
    let (typed, since, held) = board(ctx, |b| (b.typed.clone(), b.since, b.held));
    if let Some(held) = held {
        let (name, level) = held.says();
        card(ctx, &[(level, name), ("\u{23f4} \u{23f5}".to_owned(), "Less, more")]);
    } else if !typed.is_empty() && paused(since, ui) {
        card(ctx, &following(places, &typed, ctx));
    }
}

/// Whether the last key was long enough ago; until then, looks again.
fn paused(since: f64, ui: &Ui) -> bool {
    let left = since + PAUSE - ui.input(|input| input.time);
    if left > 0.0 {
        ui.ctx().request_repaint_after(Duration::from_secs_f64(left));
    }
    left <= 0.0
}

/// What can follow the keys so far, each with what it does.
fn following(places: &[Place], typed: &str, ctx: &Context) -> Vec<(String, &'static str)> {
    let keymap = keymap(ctx);
    let there = commands::all().filter(|(place, _)| places.contains(place));
    let mut next = Vec::new();
    for (_, command) in there {
        next.extend(follows(command, &keymap, typed).map(|keys| (shown(keys), command.name)));
    }
    next
}

/// Where the card is: its foot and middle never move.
fn space(ctx: &Context, lines: usize) -> Rect {
    let window = ctx.content_rect();
    let columns = lines.clamp(1, COLUMNS);
    let count = vec2(columns_of(columns), columns_of(lines.div_ceil(columns)));
    let size = vec2(COLUMN, LINE) * count + Vec2::splat(2.0 * EDGE);
    let foot = pos2(window.center().x, 2.5_f32.mul_add(-(BAR + 4.0), window.bottom()));
    Align2::CENTER_BOTTOM.anchor_size(foot, size)
}

fn columns_of(count: usize) -> f32 {
    sin_cast::NearestFrom::nearest_from(count)
}

fn card(ctx: &Context, lines: &[(String, &'static str)]) {
    let space = space(ctx, lines.len());
    let painter = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::unique("hints")));
    painter.rect(space, 8.0, theme::CARD, (1.0, theme::ACCENT), StrokeKind::Inside);
    let rows = lines.len().div_ceil(COLUMNS.min(lines.len()).max(1)).max(1);
    for (at, line) in lines.iter().enumerate() {
        let place = vec2(columns_of(at / rows), columns_of(at % rows));
        write(&painter, space.min + Vec2::splat(EDGE) + place * vec2(COLUMN, LINE), line);
    }
}

fn write(painter: &Painter, at: Pos2, (keys, does): &(String, &'static str)) {
    let font = FontId::proportional(12.5);
    painter.text(at, Align2::LEFT_TOP, keys, font.clone(), theme::LETTERS);
    painter.text(at + vec2(34.0, 0.0), Align2::LEFT_TOP, does, font, Color32::WHITE);
}
