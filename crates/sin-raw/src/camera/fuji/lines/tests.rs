use super::super::compressed::FILTER as XTRANS;
use super::*;
use crate::scene::BAYER;

/// Lines with these readings around the place at column three of the
/// first red line.
fn around(up: u16, [left, right, higher]: [u16; 3], beside: [u16; 2]) -> Lines {
    let mut lines = Lines::new(8);
    let readings = [((RED - 1, 3), up), ((RED - 1, 2), left), ((RED - 1, 4), right)];
    for (place, value) in readings {
        lines.set(place, value);
    }
    lines.set((RED - 2, 3), higher);
    lines.set((RED, 2), beside[0]);
    lines.set((RED, 4), beside[1]);
    lines
}

fn even(up: u16, others: [u16; 3]) -> (i32, [i32; 2]) {
    let guess = around(up, others, [0, 0]).even((RED, 3));
    (guess.value, guess.changes)
}

fn odd(up: u16, sides: [u16; 2], beside: [u16; 2]) -> (i32, [i32; 2]) {
    let guess = around(up, [sides[0], sides[1], 0], beside).odd((RED, 3));
    (guess.value, guess.changes)
}

#[test]
fn an_even_place_leaves_out_what_is_farthest_from_the_one_above() {
    assert_eq!(even(100, [100, 100, 100]), (100, [0, 0]));
    assert_eq!(even(100, [500, 108, 104]), ((108 + 104 + 200) / 4, [-4, 400]));
    assert_eq!(even(100, [108, 500, 104]), ((108 + 104 + 200) / 4, [-4, 8]));
    assert_eq!(even(100, [108, 104, 500]), ((108 + 104 + 200) / 4, [-400, 8]));
}

#[test]
fn an_odd_place_lies_between_its_neighbours_unless_the_one_above_stands_out() {
    assert_eq!(odd(100, [90, 110], [200, 300]), (250, [10, -110]));
    assert_eq!(odd(100, [90, 80], [200, 300]), ((200 + 300 + 200) / 4, [10, -110]));
}

#[test]
fn only_places_the_filter_has_are_coded() {
    let coded =
        |pair: &[Line; 2]| pair.map(|(_, coded)| (0..4).filter(|&at| coded.at(at * 2)).count());
    assert_eq!(
        PAIRS.iter().flat_map(coded).collect::<Vec<_>>(),
        [0, 4, 4, 0, 2, 0, 4, 2, 2, 4, 0, 2]
    );
}

#[test]
fn readings_are_gathered_by_colour() {
    assert_eq!(
        [(0, 0), (1, 0), (0, 1), (3, 5)].map(|at| place(&BAYER, at)),
        [(2, 1), (7, 1), (8, 1), (17, 2)]
    );
    let colours = |y: usize| (0..6).map(move |x| (place(&XTRANS, (x, y)).0, XTRANS.colour(x, y)));
    let first_of = |colour: usize| [RED, GREEN, BLUE][colour];
    assert!(
        (0..6)
            .flat_map(colours)
            .all(|(line, colour)| (first_of(colour)..first_of(colour) + 6).contains(&line))
    );
}

#[test]
fn the_last_lines_of_each_colour_stand_above_the_next() {
    let mut lines = Lines::new(4);
    let last = [(RED + 2, 5), (GREEN + 5, 6), (BLUE + 2, 7)];
    for (line, value) in last {
        lines.set((line, 1), value);
    }
    lines.move_up();
    lines.close(RED);
    assert_eq!([RED - 1, GREEN - 1, BLUE - 1].map(|line| lines.at((line, 1))), [5, 6, 7]);
    assert_eq!(lines.at((RED, 0)), 5, "the end of a line is filled from above");
}
