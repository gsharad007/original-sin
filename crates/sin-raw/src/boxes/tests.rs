use super::*;
use crate::camera::cr3::tests::boxed;

#[test]
fn boxes_are_found_by_their_kind_and_nest() {
    let inner = [boxed(*b"free", &[1]), boxed(*b"want", &[2, 3])].concat();
    let bytes = [boxed(*b"skip", &[9; 5]), boxed(*b"moov", &inner)].concat();
    assert_eq!(boxes(&bytes).map(|(kind, _)| kind).collect::<Vec<_>>(), [*b"skip", *b"moov"]);
    assert_eq!(within(&bytes, *b"moov").and_then(|moov| within(moov, *b"want")), Some(&[2, 3][..]));
    assert_eq!(within(&bytes, *b"want"), None, "not at this level");
}

#[test]
fn a_box_may_run_to_the_end_or_give_its_length_in_eight_bytes() {
    assert_eq!(within(b"\0\0\0\0mdatabc", *b"mdat"), Some(&b"abc"[..]));
    let long = b"\0\0\0\x01mdat\0\0\0\0\0\0\0\x12abcd";
    assert_eq!(within(long, *b"mdat"), Some(&b"ab"[..]));
}

#[test]
fn a_box_with_a_long_name_is_found_by_that() {
    let named = |name: &[u8]| boxed(*b"uuid", &[name, &[7]].concat());
    let bytes = [named(&[0; 16]), named(&CANON)].concat();
    assert_eq!(inside(&bytes, CANON), Some(&[7][..]));
    assert_eq!(inside(&named(&[0; 16]), CANON), None);
}

#[test]
fn boxes_that_do_not_fit_end_the_search() {
    assert_eq!(boxes(b"\0\0\0\x20mdatabc").count(), 0, "longer than the file");
    assert_eq!(boxes(b"\0\0\0\x04mdat").count(), 0, "shorter than its own head");
    assert_eq!(boxes(b"\0\0").count(), 0);
}
