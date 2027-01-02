use super::writer::Writer;
use super::*;

#[test]
fn numbers_of_any_width_come_back_as_they_were_written() {
    let numbers: Vec<(u32, u32)> = (0..200_u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> (31 - i % 32), i % 32 + 1))
        .collect();
    let mut writer = Writer::default();
    for &(value, count) in &numbers {
        writer.put(value, count);
    }
    let bytes = writer.bytes();
    let mut reader = Reader::new(&bytes);
    for (value, count) in numbers {
        assert_eq!(reader.peek(count), value);
        assert_eq!(reader.bits(count), value);
    }
}

#[test]
fn runs_of_noughts_are_counted_up_to_the_most() {
    let mut writer = Writer::default();
    for run in [0, 3, 40, 70] {
        writer.run(run);
    }
    writer.put(0b0000_0101, 8);
    let bytes = writer.bytes();
    let mut reader = Reader::new(&bytes);
    assert_eq!([0; 4].map(|_| reader.noughts(100)), [0, 3, 40, 70]);
    assert_eq!((reader.noughts(4), reader.bits(4)), (4, 0b0101), "stops at the most");
}

#[test]
fn past_the_end_there_are_only_noughts() {
    let mut reader = Reader::new(&[0xff]);
    assert_eq!(reader.bits(12), 0xff0);
    assert_eq!((reader.bits(32), reader.noughts(50)), (0, 50));
    assert_eq!(Reader::new(&[]).bits(9), 0);
}

#[test]
fn passing_more_bits_than_there_are_is_noticed() {
    let mut reader = Reader::new(&[0xff; 3]);
    assert!(!reader.is_past_the_end(), "nothing is read yet");
    reader.bits(24);
    assert!(!reader.is_past_the_end(), "all are read and no more");
    reader.bits(1);
    assert!(reader.is_past_the_end());
}
