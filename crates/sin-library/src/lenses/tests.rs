use std::fs;

use exif::Field;
use sin_catalog::develop::Bend;

use super::*;

/// A made-up database in lensfun's format.
const DATABASE: &str = r#"<lensdatabase version="1">
    <mount><name>Testar Z</name></mount>
    <camera><maker>Testco</maker><model>Testco Z5</model><mount>Testar Z</mount><cropfactor>1.0</cropfactor></camera>
    <lens>
        <maker>Testco</maker>
        <model>Testco Z 35mm f/1.8</model>
        <mount>Testar Z</mount>
        <cropfactor>1.0</cropfactor>
        <calibration>
            <distortion model="ptlens" focal="35" a="0.01" b="-0.03" c="0.01"/>
            <vignetting model="pa" focal="35" aperture="1.8" distance="1000" k1="-0.6" k2="0.2" k3="0"/>
        </calibration>
    </lens>
</lensdatabase>"#;

fn ascii(tag: Tag, text: &str) -> Field {
    Field { tag, ifd_num: In::PRIMARY, value: Value::Ascii(vec![text.as_bytes().to_vec()]) }
}

fn rational(tag: Tag, num: u32, denom: u32) -> Field {
    Field { tag, ifd_num: In::PRIMARY, value: Value::Rational(vec![exif::Rational { num, denom }]) }
}

/// A small JPEG whose details carry `fields`.
fn photo(fields: &[Field]) -> Vec<u8> {
    let mut writer = exif::experimental::Writer::new();
    for field in fields {
        writer.push_field(field);
    }
    let mut tiff = Cursor::new(Vec::new());
    writer.write(&mut tiff, false).expect("exif");
    let jpeg = crate::picture::encode_jpeg(&image::DynamicImage::new_rgb8(12, 8), 80);
    let payload = [b"Exif\0\0".as_slice(), &tiff.into_inner()].concat();
    let length = u16::try_from(payload.len() + 2).expect("small");
    [&jpeg[..2], &[0xFF, 0xE1], &length.to_be_bytes(), &payload, &jpeg[2..]].concat()
}

fn taken(lens: &str) -> Vec<Field> {
    let full_frame = Field {
        tag: Tag::FocalLengthIn35mmFilm,
        ifd_num: In::PRIMARY,
        value: Value::Short(vec![35]),
    };
    vec![
        ascii(Tag::Make, "Testco"),
        ascii(Tag::Model, "Testco Z5"),
        ascii(Tag::LensModel, lens),
        rational(Tag::FocalLength, 35, 1),
        rational(Tag::FNumber, 18, 10),
        full_frame,
    ]
}

/// A library folder with the photos, and a database folder.
fn library(photos: &[(&str, Vec<u8>)]) -> (tempfile::TempDir, Lenses) {
    let root = tempfile::tempdir().expect("temp");
    let database = root.path().join("lensfun");
    fs::create_dir(&database).expect("folder");
    fs::write(database.join("mil-testco.xml"), DATABASE).expect("write");
    fs::write(database.join("notes.txt"), "not a database").expect("write");
    for (name, bytes) in photos {
        fs::write(root.path().join(name), bytes).expect("write");
    }
    let lenses = read(&[database, root.path().join("missing")]);
    (root, lenses)
}

#[test]
fn a_photos_lens_is_found_from_its_details() {
    let (root, lenses) = library(&[("a.jpg", photo(&taken("Testco Z 35mm f/1.8")))]);
    assert_eq!(lenses.len(), 1);
    let shot = shot(root.path(), Path::new("a.jpg")).expect("details");
    assert_eq!((shot.focal, shot.aperture, shot.crop), (35.0, Some(1.8), Some(1.0)));
    let found = profile_for(root.path(), Path::new("a.jpg"), &lenses).expect("found");
    assert_eq!(found.lens, "Testco Z 35mm f/1.8");
    assert!(matches!(found.profile.bend, Some(Bend::PtLens(_))));
    assert!(found.profile.shade.is_some(), "the aperture was given");
}

#[test]
fn each_reason_for_no_profile_is_said() {
    let (root, lenses) = library(&[
        ("other.jpg", photo(&taken("Testco Z 85mm f/1.8"))),
        ("bare.jpg", photo(&[ascii(Tag::Software, "Editor")])),
    ]);
    let said = |name: &str, lenses: &Lenses| profile_for(root.path(), Path::new(name), lenses);
    assert_eq!(
        said("other.jpg", &lenses),
        Err("No profile was found for the Testco Z 85mm f/1.8.".to_owned())
    );
    let unsaid = said("bare.jpg", &lenses).expect_err("no camera");
    assert!(unsaid.contains("does not say"), "{unsaid}");
    let none = said("other.jpg", &Lenses::default()).expect_err("no database");
    assert!(none.contains("No lens profiles are installed"), "{none}");
    assert_eq!(shot(root.path(), Path::new("gone.jpg")), None);
}

#[test]
fn the_database_is_looked_for_where_other_programs_put_it() {
    let (copies, own) = unix_folders(Some(Path::new("/home/a/.local/share")));
    assert_eq!(copies[0], Path::new("/usr/share/lensfun/version_1"));
    assert_eq!(copies[3], Path::new("/home/a/.local/share/lensfun/updates/version_1"));
    assert_eq!(own.as_deref(), Some(Path::new("/home/a/.local/share/lensfun")));
    let programs = tempfile::tempdir().expect("temp");
    for version in ["5.9", "5.10"] {
        fs::create_dir_all(programs.path().join("RawTherapee").join(version)).expect("folder");
    }
    let local = Some("C:/Users/a/AppData/Local".into());
    let (copies, own) = windows_folders(Some(programs.path().into()), local);
    assert_eq!(copies[0], programs.path().join("darktable/share/lensfun/version_1"));
    assert_eq!(copies[1], programs.path().join("RawTherapee/5.10/share/lensfun"));
    assert_eq!(copies.len(), 4);
    assert_eq!(own.as_deref(), Some(Path::new("C:/Users/a/AppData/Local/lensfun")));
    assert_eq!(windows_folders(None, None), (vec![], None));
}

#[test]
fn the_newest_whole_copy_is_read() {
    let root = tempfile::tempdir().expect("temp");
    let copy = |name: &str, stamp: Option<&str>| {
        let folder = root.path().join(name);
        fs::create_dir(&folder).expect("folder");
        fs::write(folder.join("lenses.xml"), DATABASE).expect("write");
        if let Some(stamp) = stamp {
            fs::write(folder.join("timestamp.txt"), stamp).expect("write");
        }
        folder
    };
    let (system, updates, unstamped) =
        (copy("system", Some("100\n")), copy("updates", Some("200")), copy("plain", None));
    let empty = root.path().join("empty");
    fs::create_dir(&empty).expect("folder");
    let copies =
        [system.clone(), updates.clone(), unstamped.clone(), empty, root.path().join("gone")];
    assert_eq!(newest(&copies), Some(updates));
    assert_eq!(newest(&[system.clone(), unstamped.clone()]), Some(system), "a stamp beats none");
    assert_eq!(newest(std::slice::from_ref(&unstamped)), Some(unstamped));
    assert_eq!(newest(&[]), None);
}
