use super::*;
use crate::fixture::{Tiff, Value};
use crate::scene::{BAYER, LONG, WIDE, jpeg_miss, readings};
use crate::tiff;

/// Covered columns on the left, which make the rows whole groups.
const EDGE: usize = 12;

fn sensor() -> Vec<u16> {
    readings(BAYER, (143.0, 4095.0), EDGE)
}

/// Fourteen readings as the camera keeps them, to the nearest it can.
fn grouped(values: &[u16]) -> [u8; GROUP_BYTES] {
    let (mut out, mut used) = (0_u128, 0);
    let mut put = |value: i32, count: u32| {
        used += count;
        out |= u128::from(value.cast_unsigned()) << (128 - used);
    };
    let mut last = [values[0], values[1]].map(|value| Last { value: value.into(), seen: true });
    put(last[0].value, 12);
    put(last[1].value, 12);
    for (three, values) in values[2..].chunks(3).enumerate() {
        let fits = |code: u32| steps(last, (three, values), 4 >> (3 - code)).map(|to| (code, to));
        let (code, (reads, after)) = (0..4).find_map(fits).expect("fits the widest step");
        put(code.cast_signed(), 2);
        for read in reads {
            put(read, 8);
        }
        last = after;
    }
    out.to_le_bytes()
}

/// What to write for three readings with this shift, and what the last
/// readings are then; none if one is out of its reach.
fn steps(
    mut last: [Last; 2],
    (three, values): (usize, &[u16]),
    shift: u32,
) -> Option<(Vec<i32>, [Last; 2])> {
    let mut reads = Vec::new();
    for (index, &value) in values.iter().enumerate() {
        let last = &mut last[(three * 3 + index) % 2];
        let read = (i32::from(value) - last.base(shift)) >> shift;
        (1..256).contains(&read).then(|| reads.push(read))?;
        last.value = last.base(shift) + (read << shift);
    }
    Some((reads, last))
}

/// The readings in one block, which starts in its middle.
fn block(samples: &[u16]) -> Vec<u8> {
    let mut data: Vec<u8> = samples.chunks(GROUP).flat_map(grouped).collect();
    data.resize(BLOCK, 0);
    data.rotate_left(TURN);
    data
}

fn file(format: u16, data: &[u8]) -> Vec<u8> {
    let short = |value: usize| Value::Shorts(vec![u16::try_from(value).unwrap_or(0)]);
    let mut file = Tiff::new(false);
    let start = file.blob(data);
    let size = [(WIDTH, WIDE + EDGE), (HEIGHT, LONG), (LEFT, EDGE), (TOP, 0)];
    let ends = [(RIGHT, WIDE + EDGE), (BOTTOM, LONG), (FILTER, 1), (FORMAT, format.into())];
    let mut main: Vec<_> = size.into_iter().chain(ends).map(|(tag, v)| (tag, short(v))).collect();
    main.extend(BLACK.map(|tag| (tag, short(128))));
    main.push((START, Value::Longs(vec![start])));
    let first = file.directory(&main, 0);
    let mut bytes = file.finished(first);
    bytes[2] = b'U';
    bytes
}

fn camera(bytes: &[u8]) -> Option<Camera> {
    read(bytes, &tiff::directories(bytes)?)
}

#[test]
fn the_files_jpeg_and_the_size_to_show_are_found() {
    let mut file = Tiff::new(false);
    let short = |value| Value::Shorts(vec![value]);
    let sides = [(LEFT, short(8)), (TOP, short(4)), (RIGHT, short(48)), (BOTTOM, short(34))];
    let tags = [&sides[..], &[(JPEG, Value::Undefined(b"a jpeg".to_vec()))]].concat();
    let first = file.directory(&tags, 0);
    let mut bytes = file.finished(first);
    bytes[2] = b'U';
    assert_eq!(jpeg(&bytes), Some(&b"a jpeg"[..]));
    assert_eq!(crate::size(&bytes), Some((40, 30)));
}

#[test]
fn a_panasonic_file_develops_like_its_jpeg() {
    let bytes = file(4, &block(&sensor()));
    assert!(is_rw2(&bytes));
    assert!(jpeg_miss(&bytes) <= 6);
}

#[test]
fn the_file_says_what_is_shown_and_how_black_reads() {
    let camera = camera(&file(4, &block(&sensor()))).expect("read");
    assert_eq!((camera.readings.width, camera.readings.height), (WIDE, LONG));
    assert_eq!((camera.black, camera.bits), (([143.0; 3], true), 12));
}

#[test]
fn readings_that_hardly_change_are_kept_as_they_are() {
    let values: Vec<u16> = (0..14).map(|index| 1000 + index * 7).collect();
    assert_eq!(group(u128::from_le_bytes(grouped(&values))).to_vec(), values);
}

#[test]
fn a_group_may_start_with_noughts() {
    let bits = |parts: &[(u128, u32)]| {
        let placed = parts.iter().fold((0, 128), |(out, left), &(value, count)| {
            (out | value << (left - count), left - count)
        });
        group(placed.0)
    };
    let dark = bits(&[(0, 8), (0, 8), (0, 2), (0x12, 8), (0x3, 4)]);
    assert_eq!(dark[..3], [0, 0, 0x123], "the first above nought is given whole");
    assert_eq!(bits(&[]), [0; GROUP]);
}

#[test]
fn what_cannot_be_read_is_refused() {
    assert!(camera(&file(6, &block(&sensor()))).is_none(), "kept another way");
    let samples = |shape| samples(&[0; 100], shape);
    assert_eq!(samples((WIDE, LONG)), None, "no whole groups");
    assert_eq!(samples((GROUP * 1000, 1000)), None, "too short");
    assert_eq!(samples((0, 10)), None);
}
