//! The lines of the page of keys, made from the commands, and which column
//! each part goes in.

use crate::app::keymap::Keymap;
use crate::view::commands::{self, Group, shown};

/// How much of a line its keys may take.
const LONG: usize = 26;

/// The keys of one line, and what they do.
pub(super) type Line = (String, &'static str);
/// Lines that belong together, under a name.
pub(super) type Part = (&'static str, Vec<Line>);

/// Keys that belong to what they are pressed on, and cannot be changed.
const ALWAYS: [(&str, &str); 6] = [
    ("Shift+arrows", "Choose all from here to there"),
    ("Ctrl+arrows", "Go there, choosing nothing"),
    ("Arrows", "In a panel: about in it"),
    ("Enter", "On a slider: type its number"),
    ("Arrows  Space", "With a tool: move it, press"),
    ("Shift+letter", "Right-click, by its letters"),
];

fn always() -> Part {
    ("Always so", ALWAYS.map(|(keys, line)| (keys.to_owned(), line)).into())
}

/// Every key there is, the groups of one name together, and in them the
/// commands of one line.
pub(super) fn parts(keymap: &Keymap) -> Vec<Part> {
    let groups: Vec<_> = commands::groups().collect();
    let named = groups.chunk_by(|one, next| one.name == next.name).filter_map(|groups| {
        let (first, _) = groups.split_first()?;
        Some((first.name, groups.iter().flat_map(|group| lines(group, keymap)).collect()))
    });
    named.filter(|(_, lines): &Part| !lines.is_empty()).chain([always()]).collect()
}

fn lines(group: &Group, keymap: &Keymap) -> Vec<Line> {
    let named = group.commands.chunk_by(|one, next| one.line == next.line);
    let lines = named.filter_map(|commands| {
        let (first, _) = commands.split_first()?;
        let keys = commands.iter().flat_map(|command| command.keys(keymap)).map(shown);
        Some((run(&keys.collect::<Vec<_>>()), first.line))
    });
    lines.filter(|(keys, _)| !keys.is_empty()).collect()
}

/// The keys side by side, or the first and last of a long row of them.
fn run(keys: &[String]) -> String {
    let whole = keys.join("  ");
    match keys {
        [first, _, _, .., last] if whole.len() > LONG => format!("{first} \u{2026} {last}"),
        _ => whole,
    }
}

/// The parts in so many columns, each about as long as the others.
pub(super) fn spread(parts: Vec<Part>, count: usize) -> Vec<Vec<Part>> {
    let long = |part: &Part| part.1.len() + 2;
    let most = parts.iter().map(long).sum::<usize>().div_ceil(count).max(1);
    let mut columns: Vec<Vec<Part>> = (0..count).map(|_| Vec::new()).collect();
    let mut taken = 0;
    for part in parts {
        // WHY: a part goes where its middle would
        let at = ((taken + long(&part) / 2) / most).min(count.saturating_sub(1));
        taken += long(&part);
        columns.get_mut(at).into_iter().for_each(|column| column.push(part.clone()));
    }
    columns
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_row_of_keys_is_cut_to_its_ends() {
        let keys =
            |keys: &[&str]| run(&keys.iter().copied().map(str::to_owned).collect::<Vec<_>>());
        assert_eq!(keys(&["1", "2", "3"]), "1  2  3");
        let many = ["Shift+1", "Shift+2", "Shift+3", "Shift+4", "Shift+5"];
        assert_eq!(keys(&many), "Shift+1 \u{2026} Shift+5");
    }

    #[test]
    fn every_part_is_in_a_column() {
        let all = parts(&Keymap::default());
        for count in 1..=4 {
            let columns = spread(all.clone(), count);
            assert_eq!(columns.len(), count);
            assert_eq!(columns.concat(), all);
        }
    }
}
