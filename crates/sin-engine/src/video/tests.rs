use jiff::tz::Offset;

use super::*;
use sin_cast::SaturatingFrom;

fn boxed(kind: &[u8], body: &[u8]) -> Vec<u8> {
    let size = u32::try_from(body.len() + 8).expect("small");
    [&size.to_be_bytes()[..], kind, body].concat()
}

/// `mvhd` saying the video was made `unix` seconds after 1970.
fn mvhd(unix: i64) -> Vec<u8> {
    let made = u32::try_from(unix + FROM_1904).expect("fits");
    let body =
        [&[0u8; 4][..], &made.to_be_bytes(), &made.to_be_bytes(), &[0, 0, 3, 232, 0, 0, 0, 9]];
    boxed(b"mvhd", &body.concat())
}

/// Apple's `meta` box holding these keys and values.
fn apple(pairs: &[(&str, &str)], full: bool) -> Vec<u8> {
    let count = u32::try_from(pairs.len()).expect("few").to_be_bytes();
    let names: Vec<u8> =
        pairs.iter().flat_map(|(name, _)| boxed(b"mdta", name.as_bytes())).collect();
    let keys = boxed(b"keys", &[&[0u8; 4][..], &count, &names].concat());
    let items: Vec<u8> = (1u32..)
        .zip(pairs)
        .flat_map(|(index, (_, value))| {
            let data = boxed(b"data", &[&[0, 0, 0, 1, 0, 0, 0, 0][..], value.as_bytes()].concat());
            boxed(&index.to_be_bytes(), &data)
        })
        .collect();
    let handler = boxed(b"hdlr", &[0u8; 24]);
    let version = if full { &[0u8; 4][..] } else { &[] };
    boxed(b"meta", &[version, &handler, &keys, &boxed(b"ilst", &items)].concat())
}

/// User data text as MOV files keep it: a length, a language, the text.
fn text(kind: &[u8], text: &str) -> Vec<u8> {
    let length = u16::try_from(text.len()).expect("short").to_be_bytes();
    boxed(kind, &[&length[..], &[0x15, 0xc7], text.as_bytes()].concat())
}

fn zone(hours: i8) -> TimeZone {
    TimeZone::fixed(Offset::constant(hours))
}

/// 2023-05-14 10:20:30 as seconds, the time the Apple keys give.
fn clock() -> i64 {
    UtcSecond::from_civil(2023, 5, 14, (10, 20, 30)).expect("date").unix()
}

#[test]
fn a_zones_offset_is_the_one_it_had_then() {
    let utc = UtcSecond::from_unix(1_700_000_000);
    assert_eq!(offset_then(utc, &zone(9)), Some(9 * 3600));
    assert_eq!(offset_then(utc, &zone(-7)), Some(-7 * 3600));
    let paris = TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").expect("a zone");
    let (winter, summer) =
        (UtcSecond::from_unix(1_700_000_000), UtcSecond::from_unix(1_690_000_000));
    assert_eq!(
        (offset_then(winter, &paris), offset_then(summer, &paris)),
        (Some(3600), Some(7200))
    );
}

/// Feeds `file` through a sniffer `step` bytes at a time.
fn sniffed(file: &[u8], step: usize) -> Option<Vec<u8>> {
    let mut sniffer = Sniffer::default();
    file.chunks(step).for_each(|chunk| sniffer.feed(chunk));
    sniffer.moov()
}

#[test]
fn the_moov_box_is_caught_at_either_end_however_the_file_arrives() {
    let moov = boxed(b"moov", &mvhd(1_700_000_000));
    let ftyp = boxed(b"ftyp", b"isom\0\0\x02\0");
    let mdat = boxed(b"mdat", &[9u8; 5000]);
    let first = [&ftyp[..], &moov, &mdat].concat();
    let last = [&ftyp[..], &mdat, &moov].concat();
    for step in [1, 7, 4096] {
        assert_eq!(sniffed(&first, step).as_deref(), Some(&moov[8..]), "{step}");
        assert_eq!(sniffed(&last, step).as_deref(), Some(&moov[8..]), "{step}");
    }
    let mut large = [&1u32.to_be_bytes()[..], b"mdat", &5016u64.to_be_bytes()].concat();
    large.extend([9u8; 5000]);
    assert_eq!(sniffed(&[&ftyp[..], &large, &moov].concat(), 64).as_deref(), Some(&moov[8..]));
    let open = [&0u32.to_be_bytes()[..], b"moov", &mvhd(1_700_000_000)].concat();
    assert_eq!(sniffed(&[&ftyp[..], &open].concat(), 5), Some(mvhd(1_700_000_000)));
}

#[test]
fn files_that_are_not_boxes_give_nothing() {
    assert_eq!(sniffed(b"\xff\xd8\xff\xe0 a jpeg and more", 3), None);
    assert_eq!(sniffed(&[0, 0, 0, 4, b'f', b't', b'y', b'p'], 3), None, "smaller than its header");
    assert_eq!(sniffed(&boxed(b"ftyp", b"isom"), 3), None, "no moov");
    let huge = [&u32::MAX.to_be_bytes()[..], b"moov"].concat();
    assert_eq!(sniffed(&huge, 3), None, "too big to keep");
}

#[test]
fn an_iphone_video_says_its_own_clock_place_and_model() {
    let keys = [
        ("com.apple.quicktime.creationdate", "2023-05-14T10:20:30-0700"),
        ("com.apple.quicktime.location.ISO6709", "+37.7858-122.4064+010.000/"),
        ("com.apple.quicktime.model", "iPhone 14 Pro"),
        ("com.apple.quicktime.content.identifier", "8E7D0E6C-1B7E-4C8B-9E2A-1A2B3C4D5E6F"),
    ];
    let moov = [mvhd(1_684_084_830), apple(&keys, false)].concat();
    let said = said(&moov);
    let clock = clock();
    assert_eq!(said.local, Some(LocalSecond::from_unix(clock)), "its own clock, not this one");
    assert_eq!(said.utc, Some(UtcSecond::from_unix(clock + 7 * 3600)));
    assert_eq!(said.place, Place::try_new(37.7858, -122.4064, Some(10.0)));
    assert_eq!(said.camera, Camera::parse("iPhone 14 Pro"));
    assert_eq!(said.live, LiveId::parse("8E7D0E6C-1B7E-4C8B-9E2A-1A2B3C4D5E6F"), "a Live Photo's");
}

#[test]
fn other_phones_give_only_universal_time() {
    let user = boxed(
        b"udta",
        &[text(b"\xa9xyz", "+48.8584+002.2945/"), text(b"\xa9mod", "Pixel 8")].concat(),
    );
    let moov = [mvhd(1_700_000_000), user].concat();
    let said = said(&moov);
    assert_eq!(said.utc, Some(UtcSecond::from_unix(1_700_000_000)));
    assert_eq!(said.local, None, "its clock is worked out from the photos around it");
    assert_eq!(said.place, Place::try_new(48.8584, 2.2945, None));
    assert_eq!(said.camera, Camera::parse("Pixel 8"));
}

#[test]
fn a_creation_date_without_an_offset_keeps_the_universal_time_from_mvhd() {
    let keys = [("com.apple.quicktime.creationdate", "2023-05-14T10:20:30")];
    let mp4_meta = boxed(b"udta", &apple(&keys, true));
    let said = said(&[mvhd(1_700_000_000), mp4_meta].concat());
    let clock = clock();
    assert_eq!(said.local, Some(LocalSecond::from_unix(clock)));
    assert_eq!(said.utc, Some(UtcSecond::from_unix(1_700_000_000)));
    let zulu = civil("2023-05-14T10:20:30Z").expect("parsed");
    assert_eq!(zulu, (LocalSecond::from_unix(clock), Some(UtcSecond::from_unix(clock))));
    assert_eq!(civil("sometime"), None);
}

#[test]
fn unset_and_long_mvhd_times() {
    assert_eq!(said(&mvhd(0)), Said::default(), "a clock never set");
    let made = 1_700_000_000u64 + u64::try_from(FROM_1904).expect("positive");
    let long = boxed(b"mvhd", &[&[1u8, 0, 0, 0][..], &made.to_be_bytes()].concat());
    assert_eq!(said(&long).utc, Some(UtcSecond::from_unix(1_700_000_000)));
    assert_eq!(recorded(&[2, 0, 0, 0, 1, 2, 3, 4]), None, "an unknown version");
}

#[test]
fn iso_6709_points_in_degrees_minutes_and_seconds() {
    let close = |text: &str, latitude: f64, longitude: f64| {
        let place = iso6709(text).unwrap_or_else(|| panic!("{text}"));
        assert!((place.latitude() - latitude).abs() < 1e-4, "{text}: {}", place.latitude());
        assert!((place.longitude() - longitude).abs() < 1e-4, "{text}: {}", place.longitude());
    };
    close("+37.7858-122.4064/", 37.7858, -122.4064);
    close("+37.7858-122.4064+10.000CRSWGS_84/", 37.7858, -122.4064);
    close("+3747.148-12224.384/", 37.785_8, -122.406_4);
    close("-334512.5+1511234.5/", -33.753_47, 151.209_58);
    assert_eq!(iso6709("+1-2/"), None, "too few digits");
    assert_eq!(iso6709("nowhere"), None);
    assert_eq!(user_text(&[0, 9]), None, "cut short");
}

/// A clip from the real ffmpeg, when this machine has one, made at
/// 17:20:30 universal time on 14 May 2023 in San Francisco.
fn ffmpeg_clip(folder: &std::path::Path) -> Option<Vec<u8>> {
    let clip = folder.join("clip.mp4");
    let picture = ["-f", "lavfi", "-i", "testsrc=duration=1:size=32x32", "-pix_fmt", "yuv420p"];
    let time = ["-metadata", "creation_time=2023-05-14T17:20:30Z"];
    let place = ["-metadata", "location=+37.7858-122.4064/"];
    let arguments = [&picture[..], &time, &place].concat();
    let made = sin_fixtures::filmed(&arguments, &clip).expect("filmed");
    made.then(|| std::fs::read(&clip).expect("clip"))
}

#[test]
fn a_real_mp4_from_ffmpeg_says_when_and_where() {
    let folder = tempfile::tempdir().expect("folder");
    let Some(bytes) = ffmpeg_clip(folder.path()) else { return };
    let said = said(&sniffed(&bytes, 65_536).expect("moov"));
    let utc = UtcSecond::from_civil(2023, 5, 14, (17, 20, 30)).expect("date");
    assert_eq!((said.utc, said.local), (Some(utc), None));
    let place = said.place.expect("a place");
    let near = (place.latitude() - 37.7858).abs() < 1e-4;
    assert!(near && (place.longitude() + 122.4064).abs() < 1e-4);
}

#[test]
fn a_3gpp_location_box_gives_the_place() {
    let fixed = |degrees: f64| {
        let raw = i32::saturating_from((degrees * 65_536.0).round());
        raw.to_be_bytes()
    };
    let body = [&[0u8; 6][..], b"Home\0", &[0], &fixed(-0.1276), &fixed(51.5072), &fixed(35.0)];
    let user = boxed(b"udta", &boxed(b"loci", &body.concat()));
    let place = said(&user).place.expect("a place");
    assert!((place.latitude() - 51.5072).abs() < 1e-4 && (place.longitude() + 0.1276).abs() < 1e-4);
    assert_eq!(loci(&[0, 0, 0, 0, 0, 0, b'x']), None, "no end to its name");
}

/// A MOV the real ffmpeg wrote with Apple's keys, as a Live Photo's video
/// carries them.
#[test]
fn a_real_mov_from_ffmpeg_gives_its_live_photo_identifier() {
    let folder = tempfile::tempdir().expect("folder");
    let clip = folder.path().join("live.mov");
    let id = "8E7D0E6C-1B7E-4C8B-9E2A-1A2B3C4D5E6F";
    let picture = ["-f", "lavfi", "-i", "testsrc=duration=1:size=32x32", "-pix_fmt", "yuv420p"];
    let said_by_apple = format!("com.apple.quicktime.content.identifier={id}");
    let keys = ["-movflags", "use_metadata_tags", "-metadata", &said_by_apple];
    if !sin_fixtures::filmed(&[&picture[..], &keys].concat(), &clip).expect("filmed") {
        return;
    }
    let bytes = std::fs::read(&clip).expect("clip");
    assert_eq!(said(&sniffed(&bytes, 4096).expect("moov")).live, LiveId::parse(id));
}

#[test]
fn a_video_from_a_year_no_calendar_has_says_no_time() {
    let made = |seconds: u64| recorded(&[&[1, 0, 0, 0][..], &seconds.to_be_bytes()].concat());
    assert_eq!(made(1_700_000_000 + 2_082_844_800), Some(UtcSecond::from_unix(1_700_000_000)));
    assert_eq!([i64::MAX.unsigned_abs(), 400_000_000_000].map(made), [None; 2]);
}
