use super::*;

/// The packet of these tests, and the info of its item.
const PACKET: &str = "<packet>";
const DESCRIBED: &[u8] = b"\0\0mime\0application/rdf+xml\0";

fn whole(kind: [u8; 4], parts: &[&[u8]]) -> Vec<u8> {
    boxed(kind, &parts.concat()).expect("a box")
}

/// An item's info in `iinf`.
fn info(id: u8, said: &[u8]) -> Vec<u8> {
    whole(*b"infe", &[&[2, 0, 0, 0, 0, id], said])
}

/// An item's place in `iloc`: one run of this many bytes at `at`.
fn place(id: u8, at: usize, length: u8) -> Vec<u8> {
    let at = u32::try_from(at).expect("small").to_be_bytes();
    [&[0, id, 0, 0, 0, 1][..], &at, &[0, 0, 0, length]].concat()
}

/// A file whose picture is item 5, made from an item 8 that has no bytes,
/// and once `told` with the packet as item 9; its counts and ids in the
/// wide form if asked.
fn laid_out(wide: bool, told: bool, (picture, packet): (usize, usize)) -> Vec<u8> {
    let number = |n: u8| if wide { vec![0, 0, 0, n] } else { vec![0, n] };
    let version: &[u8] = if wide { &[1, 0, 0, 0] } else { &[0; 4] };
    let more = |bytes: Vec<u8>| if told { bytes } else { Vec::new() };
    let iloc = [place(5, picture, 3), more(place(9, packet, 8))].concat();
    let infos = [info(5, b"\0\0av01\0"), info(8, b"\0\0iden\0"), more(info(9, DESCRIBED))];
    let refers = |kind, from| whole(kind, &[&number(from), &[0, 1], &number(5)]);
    let own = if wide { refers(*b"dimg", 8) } else { Vec::new() };
    let references = [own, more(refers(*b"cdsc", 9))].concat();
    let iref =
        if references.is_empty() { Vec::new() } else { whole(*b"iref", &[version, &references]) };
    let meta = [
        whole(*b"pitm", &[version, &number(5)]),
        whole(*b"iloc", &[&[0, 0, 0, 0, 0x44, 0, 0, 1 + u8::from(told)], &iloc]),
        whole(*b"iinf", &[version, &number(2 + u8::from(told)), &infos.concat()]),
        iref,
    ];
    let data = [whole(*b"mdat", &[b"pic"]), more(whole(*b"mdat", &[PACKET.as_bytes()]))].concat();
    [whole(*b"ftyp", &[b"avif"]), whole(*b"meta", &[&[0; 4], &meta.concat()]), data].concat()
}

#[test]
fn the_packet_is_an_item_that_describes_the_picture_and_all_else_is_as_it_was() {
    for wide in [false, true] {
        let size = |told| laid_out(wide, told, (0, 0)).len();
        let plain = laid_out(wide, false, (size(false) - 3, 0));
        let packet = size(true) - PACKET.len();
        let wanted = laid_out(wide, true, (packet - 8 - 3, packet));
        assert_eq!(with(&plain, PACKET), Some(wanted), "wide: {wide}");
    }
}
