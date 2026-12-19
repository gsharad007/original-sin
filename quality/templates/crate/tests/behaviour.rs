//! Behaviour scenarios: runs each scenario in features/ against the crate.

use cucumber::{World, given, then, when};
use template_crate::add;

#[derive(Debug, Default, World)]
struct Counts {
    held: u32,
    total: Option<u32>,
}

#[given(expr = "a count of {int}")]
const fn a_count_of(world: &mut Counts, held: u32) {
    world.held = held;
}

#[when(expr = "{int} more arrive(s)")]
const fn more_arrive(world: &mut Counts, more: u32) {
    world.total = add(world.held, more);
}

#[then(expr = "the total is {int}")]
fn the_total_is(world: &mut Counts, total: u32) {
    assert_eq!(world.total.take(), Some(total), "the total after the arrivals");
}

#[then("the total does not fit")]
fn the_total_does_not_fit(world: &mut Counts) {
    assert_eq!(world.total.take(), None, "a total past u32::MAX");
}

fn main() {
    futures::executor::block_on(Counts::cucumber().fail_on_skipped().run_and_exit("features"));
}
