#![expect(
    dead_code,
    unreachable_pub,
    clippy::expect_used,
    clippy::unwrap_used,
    reason = "each test crate uses a different part of the shared support, and a test stops at the first broken expectation"
)]

use std::fs;
use std::io::Cursor;
use std::path::Path;

use exif::{Field, In, Tag, Value};
use image::{Rgb, RgbImage};
use sin_core::{Action, CopyJob, Decisions, Layout, Plan, Roots};
use sin_engine::fixture::{text as field, with_exif as with_fields};
use sin_engine::{
    Cancel, Keep, Outcome, Rewritten, Scan, ScanOptions, Thoroughness, absolve, choose_roots, scan,
};
use tempfile::TempDir;

pub const TAKEN: &str = "2024:03:15 10:20:30";

/// A library and a Takeout, each in a folder of its own that goes when
/// the test ends.
pub struct World {
    pub library: TempDir,
    pub takeout: TempDir,
}

/// Two empty folders.
pub fn world() -> World {
    World { library: TempDir::new().unwrap(), takeout: TempDir::new().unwrap() }
}

/// The photo most tests copy, taken at [`TAKEN`].
pub fn original() -> Vec<u8> {
    with_exif(&jpeg(400, 300, 10), TAKEN)
}

/// The library and the Takeout each holding the [`original`] as `A.jpg`.
pub fn same_in_both(world: &World) {
    let original = original();
    put(world.library.path(), "2024/A.jpg", &original);
    put(world.takeout.path(), "Photos from 2024/A.jpg", &original);
}

/// That the Takeout's `C.jpg` landed in the library under the day its
/// sidecar gives, the file dated then.
pub fn landed_on_its_day(library: &Path) {
    let landed = library.join("2024/2024-03-09/C.jpg");
    let mtime = landed.metadata().unwrap().modified().unwrap();
    let seconds = mtime.duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    assert_eq!(seconds, 1_710_000_000, "dated as the sidecar says");
}

pub fn jpeg(width: u32, height: u32, shade: u8) -> Vec<u8> {
    let image = RgbImage::from_fn(width, height, |x, y| {
        Rgb([shade, u8::try_from(x % 256).unwrap_or(0), u8::try_from(y % 256).unwrap_or(0)])
    });
    let mut bytes = Cursor::new(Vec::new());
    image.write_to(&mut bytes, image::ImageFormat::Jpeg).expect("encode");
    bytes.into_inner()
}

pub fn with_exif(jpeg: &[u8], taken: &str) -> Vec<u8> {
    with_fields(jpeg, &[field(Tag::DateTimeOriginal, taken), field(Tag::Model, "TestCam")])
}

/// A photo taken at `taken` on a clock `offset` (`+09:00`) from universal
/// time, as phones say.
pub fn with_offset(jpeg: &[u8], taken: &str, offset: &str) -> Vec<u8> {
    let time = field(Tag::DateTimeOriginal, taken);
    with_fields(jpeg, &[time, field(Tag::OffsetTimeOriginal, offset), field(Tag::Model, "Pixel 8")])
}

pub fn put(root: &Path, relative: &str, bytes: &[u8]) {
    let path = root.join(relative);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

pub const fn quiet(_: sin_engine::Progress) {}

pub fn roots(library: &Path, takeout: &Path) -> Roots {
    choose_roots(library, takeout).unwrap()
}

pub fn run_with(roots: &Roots, options: &ScanOptions) -> Scan {
    scan(roots, options, &Cancel::default(), &quiet).unwrap()
}

pub fn run_quick(roots: &Roots) -> Scan {
    run_with(roots, &ScanOptions::new(Thoroughness::Quick))
}

pub fn jobs_of(found: Scan) -> Vec<CopyJob> {
    let plan = Plan::new(&found.library, &found.takeout, found.judgements, Layout::YearDay);
    plan.actions(&Decisions::new())
        .into_iter()
        .filter_map(|a| if let Action::Copy(job) = a { Some(job) } else { None })
        .collect()
}

/// Keeps nothing beside a copy.
pub const NOTHING: Keep<'_> = &|_, _| Ok(false);

/// Copies the files, keeping nothing beside them.
pub fn copied(roots: &Roots, jobs: &[CopyJob]) -> Vec<Outcome> {
    absolve(roots, (jobs, &Rewritten::default(), NOTHING), &Cancel::default(), &quiet)
}

pub fn zip_of(path: &Path, entries: &[(&str, &[u8])]) {
    use std::io::Write;
    let mut writer = zip::ZipWriter::new(fs::File::create(path).unwrap());
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, bytes) in entries {
        writer.start_file(*name, options).unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer.finish().unwrap();
}

pub fn sidecar(taken: i64, extra: &str) -> String {
    format!(r#"{{"title":"x","photoTakenTime":{{"timestamp":"{taken}","formatted":"x"}}{extra}}}"#)
}

pub fn gradient(width: u32, height: u32) -> RgbImage {
    RgbImage::from_fn(width, height, |x, y| {
        let brightness = u8::try_from(x * 255 / width.max(1)).unwrap_or(255);
        let tint = u8::try_from(y * 255 / height.max(1)).unwrap_or(255);
        Rgb([brightness, tint, 255 - brightness / 2])
    })
}

pub fn encode(image: &RgbImage) -> Vec<u8> {
    let mut bytes = Cursor::new(Vec::new());
    image.write_to(&mut bytes, image::ImageFormat::Jpeg).expect("encode");
    bytes.into_inner()
}

pub fn with_orientation(jpeg: &[u8], orientation: u16) -> Vec<u8> {
    let field = Field {
        tag: Tag::Orientation,
        ifd_num: In::PRIMARY,
        value: Value::Short(vec![orientation]),
    };
    with_fields(jpeg, &[field])
}

fn rationals(parts: &[(u32, u32)]) -> Value {
    Value::Rational(parts.iter().map(|&(num, denom)| exif::Rational { num, denom }).collect())
}

/// 51 deg 30'N 0 deg 7'30"W, 35 m below sea level (to test the altitude reference).
pub fn with_gps(jpeg: &[u8]) -> Vec<u8> {
    let gps = |tag: Tag, value: Value| Field { tag, ifd_num: In::PRIMARY, value };
    let fields = [
        gps(Tag::GPSLatitudeRef, Value::Ascii(vec![b"N".to_vec()])),
        gps(Tag::GPSLatitude, rationals(&[(51, 1), (30, 1), (0, 1)])),
        gps(Tag::GPSLongitudeRef, Value::Ascii(vec![b"W".to_vec()])),
        gps(Tag::GPSLongitude, rationals(&[(0, 1), (7, 1), (30, 1)])),
        gps(Tag::GPSAltitudeRef, Value::Byte(vec![1])),
        gps(Tag::GPSAltitude, rationals(&[(35, 1)])),
    ];
    with_fields(jpeg, &fields)
}

pub fn boxed(kind: &[u8], body: &[u8]) -> Vec<u8> {
    let size = u32::try_from(body.len() + 8).unwrap();
    [&size.to_be_bytes()[..], kind, body].concat()
}

/// An MP4 file as Android phones write one: universal time in `mvhd` and
/// the phone's model, nothing of its clock.
pub fn android_video(unix: i64) -> Vec<u8> {
    let made = u32::try_from(unix + 2_082_844_800).unwrap().to_be_bytes();
    let mvhd = boxed(b"mvhd", &[&[0u8; 4][..], &made, &made, &[0, 0, 3, 232, 0, 0, 0, 9]].concat());
    let model = boxed(b"\xa9mod", &[&[0, 7, 0x15, 0xc7][..], b"Pixel 8"].concat());
    let ftyp = boxed(b"ftyp", b"isom\0\0\x02\0");
    [ftyp, boxed(b"moov", &[mvhd, boxed(b"udta", &model)].concat())].concat()
}
