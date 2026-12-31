use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

/// How many files are worked on at once.
// WHY: most of the time goes to waiting until the disk says it has written one, which it does for several together
const AT_ONCE: usize = 4;

/// Whether to begin no more, asked before each, and what is told how many
/// are done, on the thread that asked for the work.
pub type Told<'a> = (&'a (dyn Fn() -> bool + Sync), &'a dyn Fn(usize));

/// Does `work` to each file, a few at once, and gives the answers in the
/// order of `files`.
///
/// Each thread has what `begin` gives it to itself. Those not begun when it
/// was over are the last ones, and have no answer.
pub fn several<I: Sync, W, T: Send>(
    files: &[I],
    (is_over, tell): Told<'_>,
    begin: impl Fn() -> W + Sync,
    work: impl Fn(&mut W, &I) -> T + Sync,
) -> Vec<T> {
    let next = AtomicUsize::new(0);
    let one_by_one = |done: Sender<(usize, T)>| {
        let mut own = begin();
        while !is_over() {
            let at = next.fetch_add(1, Ordering::Relaxed);
            let Some(file) = files.get(at) else { return };
            drop(done.send((at, work(&mut own, file))));
        }
    };
    thread::scope(|scope| {
        let (done, ended) = channel();
        for done in vec![done; AT_ONCE.min(files.len())] {
            scope.spawn(|| one_by_one(done));
        }
        in_order(ended, tell)
    })
}

/// The answers by their number, each told of as it comes.
fn in_order<T>(ended: Receiver<(usize, T)>, tell: &dyn Fn(usize)) -> Vec<T> {
    let mut answers = Vec::new();
    for answer in ended {
        answers.push(answer);
        tell(answers.len());
    }
    answers.sort_unstable_by_key(|(at, _)| *at);
    answers.into_iter().map(|(_, answer)| answer).collect()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::sync::Barrier;
    use std::sync::atomic::AtomicBool;

    use super::*;

    #[test]
    fn the_answers_are_in_order_and_told_one_by_one() {
        let files: Vec<usize> = (0..100).collect();
        let told = RefCell::new(Vec::new());
        let tell = |done| told.borrow_mut().push(done);
        let answers = several(&files, (&|| false, &tell), || 1, |one, file| file + *one);
        assert_eq!(answers, (1..=100).collect::<Vec<_>>());
        assert_eq!(told.into_inner(), (1..=100).collect::<Vec<_>>());
        let none: [usize; 0] = [];
        assert_eq!(several(&none, (&|| false, &|_| {}), || (), |(), file| *file), none);
    }

    #[test]
    fn a_few_are_worked_on_at_once_each_thread_with_what_is_its_own() {
        let all_there = Barrier::new(AT_ONCE);
        let counted = several(
            &[(); AT_ONCE],
            (&|| false, &|_| {}),
            || 0,
            |count, ()| {
                all_there.wait();
                *count += 1;
                *count
            },
        );
        assert_eq!(counted, [1; AT_ONCE]);
    }

    #[test]
    fn once_over_no_more_are_begun_and_those_begun_are_told() {
        let files: Vec<usize> = (0..1000).collect();
        let stopped = AtomicBool::new(false);
        let begun = AtomicUsize::new(0);
        let tell = |done| {
            if done == 3 {
                stopped.store(true, Ordering::Relaxed);
            }
        };
        let is_over = || stopped.load(Ordering::Relaxed);
        let answers = several(
            &files,
            (&is_over, &tell),
            || (),
            |(), file| {
                begun.fetch_add(1, Ordering::Relaxed);
                thread::sleep(std::time::Duration::from_millis(1));
                *file
            },
        );
        assert_eq!(answers.len(), begun.into_inner());
        assert!(answers.len() < 100 && answers.iter().copied().eq(0..answers.len()));
    }
}
