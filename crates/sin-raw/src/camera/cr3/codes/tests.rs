use super::*;
use crate::bits::writer::Writer;

/// Numbers put into the code that whoever reads them asks for: it says
/// what it foretells of each, and what is off from that is written.
pub(crate) struct Wanted<'a> {
    pub numbers: &'a [i32],
    pub writer: Writer,
    long: usize,
}

impl<'a> Wanted<'a> {
    pub(crate) fn new(numbers: &'a [i32]) -> Self {
        Self { numbers, writer: Writer::default(), long: 0 }
    }
}

impl Source for Wanted<'_> {
    fn code(&mut self, size: Size, (foretold, less): (i32, u32)) -> u32 {
        let (&number, rest) = self.numbers.split_first().expect("a number for every place");
        self.numbers = rest;
        let code = unsigned(number - foretold) - less;
        put(&mut self.writer, size, code);
        code
    }

    fn run(&mut self, value: i32, most: usize) -> usize {
        let run = self.numbers.iter().take(most).take_while(|&&number| number == value).count();
        self.numbers = &self.numbers[run..];
        let mut told = usize::from(run > 0);
        self.writer.put(u32::from(run > 0), 1);
        while (1..most).contains(&told) {
            let bits = left_over(self.long);
            let more = run - told >= 1 << bits || run == most;
            self.writer.put(u32::from(more), 1);
            if !more {
                self.writer.put(u32::try_from(run - told).expect("short"), bits);
                self.long = self.long.saturating_sub(1);
                break;
            }
            told += 1 << bits;
            self.long += usize::from(told <= most && self.long + 1 < RUNS.len());
        }
        run
    }
}

/// Writes a code as one thought to leave over so many bits.
pub(crate) fn put(writer: &mut Writer, size: Size, code: u32) {
    let noughts = code >> size.bits;
    if noughts < size.limits.noughts {
        writer.run(noughts);
        writer.put(code, size.bits);
    } else {
        writer.run(size.limits.noughts);
        writer.put(code, size.limits.whole);
    }
}

/// The code that stands for a number.
pub(crate) const fn unsigned(number: i32) -> u32 {
    if number < 0 { (!number).cast_unsigned() * 2 + 1 } else { number.cast_unsigned() * 2 }
}

const LIMITS: Limits = Limits { noughts: 5, whole: 12, size: 7 };

#[test]
fn every_number_has_a_code_and_small_ones_small_codes() {
    assert_eq!([0, 1, 2, 3, 4].map(signed), [0, -1, 1, -2, 2]);
    assert!((-300..300).all(|number| signed(unsigned(number)) == number));
}

#[test]
fn a_code_is_noughts_then_what_is_left_over_or_follows_whole() {
    let mut writer = Writer::default();
    let size = Size { bits: 3, limits: LIMITS };
    let codes = [0, 7, 8, 39, 40, 4000];
    for code in codes {
        put(&mut writer, size, code);
    }
    let bytes = writer.bytes();
    let mut bits = Reader::new(&bytes);
    assert_eq!(codes.map(|_| size.code(&mut bits)), codes);
}

#[test]
fn the_size_follows_the_codes_up_and_down() {
    let after = |bits: u32, code: u32| {
        let mut size = Size { bits, limits: LIMITS };
        size.learn(code);
        size.bits
    };
    assert_eq!(
        [(3, 3), (3, 4), (3, 23), (3, 24), (3, 48)].map(|(bits, code)| after(bits, code)),
        [2, 3, 3, 4, 5]
    );
    assert_eq!((after(0, 0), after(7, 4000)), (0, 7), "within its limits");
}

#[test]
fn a_much_larger_neighbour_makes_the_size_grow() {
    let beside = |code: u32, above: u32| {
        let mut size = Size { bits: 7, limits: LIMITS };
        size.learn_beside(code, above);
        size.bits
    };
    assert_eq!([beside(100, 8), beside(100, 9), beside(4000, 0)], [7, 8, 7]);
}

#[test]
fn runs_of_every_length_come_back() {
    let lengths: Vec<usize> = (0..40).chain([200, 0, 1, 500, 500, 499, 30, 2, 0, 0, 500]).collect();
    let numbers: Vec<i32> = lengths
        .iter()
        .flat_map(|&length| std::iter::repeat_n(0, length).chain((length < 500).then_some(1)))
        .collect();
    let mut wanted = Wanted::new(&numbers);
    for &length in &lengths {
        assert_eq!(wanted.run(0, 500), length);
        wanted.numbers = &wanted.numbers[usize::from(length < 500)..];
    }
    let bytes = wanted.writer.bytes();
    let mut codes = Codes::new(&bytes);
    assert_eq!(lengths.iter().map(|_| codes.run(0, 500)).collect::<Vec<_>>(), lengths);
}
