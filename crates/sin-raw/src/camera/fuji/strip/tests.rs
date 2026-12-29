use std::collections::HashMap;

use super::super::compressed::FILTER as XTRANS;
use super::*;
use crate::bits::Reader;
use crate::bits::writer::Writer;
use crate::camera::fuji::codes::Foretold;
use crate::scene::BAYER;

/// The readings of a strip put in the code the decoder asks for: it is
/// told what the decoder foretells, and writes how far off that is.
struct Wanted<'a> {
    rows: &'a [u16],
    /// Where in six rows the reading for a place in the lines is.
    places: HashMap<(usize, usize), usize>,
    /// How many readings are written, and of how many a strip's six rows
    /// are.
    written: usize,
    writer: Writer,
}

impl Source for &mut Wanted<'_> {
    fn next(&mut self, place: (usize, usize), foretold: Foretold) -> u32 {
        let six = self.places.len();
        let at = self.written / six * six + self.places[&place];
        let code = code(foretold, self.rows[at].into());
        let noughts = code >> foretold.size;
        if noughts < foretold.whole() {
            self.writer.run(noughts);
            self.writer.put(code, foretold.size);
        } else {
            self.writer.run(foretold.whole());
            self.writer.put(code - 1, foretold.depth);
        }
        self.written += 1;
        code
    }
}

/// The code that makes `value` of what was foretold: the shorter way
/// round, steps on being even and steps back odd.
fn code(foretold: Foretold, value: i32) -> u32 {
    let on = value - foretold.value;
    let half = 1 << (foretold.depth - 1);
    let step = (if foretold.falling { -on } else { on } + half).rem_euclid(half * 2) - half;
    (if step < 0 { -2 * step - 1 } else { 2 * step }).cast_unsigned()
}

/// A strip's rows as the camera compresses them.
pub(crate) fn coded(rows: &[u16], across: usize, pattern: &Pattern) -> Vec<u8> {
    let six = (0..across * ROWS).map(|at| (place(pattern, (at % across, at / across)), at));
    let writer = Writer::default();
    let mut wanted = Wanted { rows, places: six.collect(), written: 0, writer };
    assert_eq!(wanted.places.len(), across * ROWS, "every reading has a place of its own");
    let made = Strip::new(&mut wanted, (across, 14), pattern).rows(rows.len() / across);
    assert_eq!(made, rows, "the encoder decodes what it writes");
    assert_eq!(wanted.written, rows.len(), "each reading is written once");
    wanted.writer.bytes()
}

fn decoded(data: &[u8], pattern: &Pattern) -> Vec<u16> {
    Strip::new(Reader::new(data), (24, 14), pattern).rows(18)
}

#[test]
fn a_strip_comes_back_as_it_was_through_either_filter() {
    let slope = |at: usize| u16::try_from(1000 + at % 24 * 90 + at / 24 * 35).unwrap_or(0);
    let rows: Vec<u16> = (0..24 * 18).map(slope).collect();
    for pattern in [XTRANS, BAYER] {
        let data = coded(&rows, 24, &pattern);
        assert!(data.len() < rows.len() * 14 / 8, "smaller than packed");
        assert_eq!(decoded(&data, &pattern), rows);
    }
}

#[test]
fn readings_that_jump_about_come_back_as_they_were() {
    let jump = |at: u32| u16::try_from(at.wrapping_mul(2_654_435_761) >> 18).unwrap_or(0);
    let mut rows: Vec<u16> = (0..24 * 12).map(jump).collect();
    rows.extend([0, 16_383].repeat(12 * 6));
    for pattern in [XTRANS, BAYER] {
        assert_eq!(decoded(&coded(&rows, 24, &pattern), &pattern), rows);
    }
}
