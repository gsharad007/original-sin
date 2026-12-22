//! What the tests ask of the letters on show.

use eframe::egui::{Context, Pos2};

use super::{Reach, Target};

/// The letters of what stands at `at`, while letters show.
pub(in crate::view) fn letters_at(ctx: &Context, at: Pos2) -> Option<String> {
    ctx.with_plugin(|reach: &mut Reach| {
        let there = |target: &&Target| target.space.expand(1.0).contains(at);
        let smallest = |a: &&Target, b: &&Target| a.space.area().total_cmp(&b.space.area());
        reach.targets.iter().filter(there).min_by(smallest).map(|target| target.name.clone())
    })?
}

/// Every set of letters on show.
pub(in crate::view) fn letters(ctx: &Context) -> Vec<String> {
    let names = |reach: &mut Reach| {
        let shown = reach.typed.is_some();
        reach.targets.iter().filter(|_| shown).map(|target| target.name.clone()).collect()
    };
    ctx.with_plugin(names).unwrap_or_default()
}
