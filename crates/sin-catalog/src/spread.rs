//! Going through a large library on every core at once, so that a change to
//! it shows without the window waiting.

use rayon::prelude::*;

/// The fewest photos worth handing to another core; no more than these are
/// gone through where they are.
const FEWEST: usize = 1024;
/// The fewest photos worth counting apart from the others.
const COUNTED: usize = 8192;

/// What `pick` gives for each item and its place, in their order, but for
/// those it gives nothing for.
pub(crate) fn picked<'a, I: Sync, T: Send>(
    items: &'a [I],
    pick: impl Fn(usize, &'a I) -> Option<T> + Sync + Send,
) -> Vec<T> {
    if items.len() <= FEWEST {
        return items.iter().enumerate().filter_map(|(at, item)| pick(at, item)).collect();
    }
    let items = items.par_iter().enumerate().with_min_len(FEWEST);
    items.filter_map(|(at, item)| pick(at, item)).collect()
}

/// What `count` makes of the items part by part, put `together` in their
/// order.
pub(crate) fn counted<'a, I: Sync, T: Default + Send>(
    items: &'a [I],
    count: impl Fn(&mut T, &'a I) + Sync + Send,
    together: impl Fn(T, T) -> T + Sync + Send,
) -> T {
    if items.len() <= COUNTED {
        return tallied(items, &count);
    }
    items.par_chunks(COUNTED).map(|part| tallied(part, &count)).reduce(T::default, together)
}

fn tallied<'a, I, T: Default>(items: &'a [I], count: &impl Fn(&mut T, &'a I)) -> T {
    let mut counts = T::default();
    for item in items {
        count(&mut counts, item);
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_few_photos_are_gone_through_at_once_whatever_the_other_cores_do() {
        let here = std::thread::current().id();
        let is_here = |_: usize, _: &usize| Some(std::thread::current().id() == here);
        assert!(picked(&vec![0; FEWEST], is_here).into_iter().all(|is_here| is_here));
        let elsewhere = |away: &mut bool, _: &usize| *away |= std::thread::current().id() != here;
        assert!(!counted(&vec![0; COUNTED], elsewhere, |one, other| one || other));
    }

    #[test]
    fn parts_come_together_in_order() {
        let items: Vec<usize> = (0..3 * COUNTED + 7).collect();
        let even = picked(&items, |at, &item| (at % 2 == 0).then_some(item));
        assert!(even.iter().copied().eq((0..items.len()).step_by(2)));
        let count = |counts: &mut Vec<usize>, &item: &usize| counts.push(item);
        assert_eq!(counted(&items, count, |one, other| [one, other].concat()), items);
        assert_eq!(counted(&[], count, |one, other| [one, other].concat()), Vec::<usize>::new());
    }
}
