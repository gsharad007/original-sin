use super::*;

#[test]
fn the_parts_of_one_export_share_their_folders() {
    let parts = [
        "ann/takeout-20250429T152021Z-001.zip/Takeout/Paris",
        "ann/takeout-20250429T152021Z-3-002.zip/Takeout/Paris",
        "ann/Takeout-20250429T152021Z-002/Takeout/Paris",
        "ann/takeout-20250429T152021Z-001 (1).zip/Takeout/Paris",
    ];
    for part in parts {
        assert_eq!(whole(Path::new(part)), Path::new("ann/takeout-20250429t152021z/Takeout/Paris"));
    }
    assert_eq!(whole(Path::new("ann/part 1.zip/Takeout")), Path::new("ann/Takeout"));
}

#[test]
fn the_file_of_an_album_is_named_so_in_google_photos() {
    let is_albums = |file: &str| {
        let file = Path::new(file);
        is_albums(file.parent().expect("folder"), file)
    };
    for name in ["metadata", "Metadaten", "metadata(1)", "M\u{c9}TADONN\u{c9}ES", "metagegevens"] {
        assert!(is_albums(&format!("ann/Takeout/Google Fotos/Oslo/{name}.json")), "{name}");
    }
    assert!(is_albums("Oslo/metadata.json"), "nothing says that it is not");
    assert!(is_albums("Takeout/old/Takeout/Google Photos/Oslo/metadata.json"));
    for other in ["Takeout/Drive/app/metadata.json", "Takeout/metadata.json"] {
        assert!(!is_albums(other), "{other}");
    }
    assert!(!is_albums("Takeout/Google Photos/Oslo/print-subscriptions.json"));
}

#[test]
fn exports_of_other_times_or_folders_do_not() {
    let whole = |folder: &str| whole(Path::new(folder));
    assert_ne!(
        whole("takeout-20250429T152021Z-001.zip/Takeout"),
        whole("takeout-20250430T152021Z-001.zip/Takeout")
    );
    assert_ne!(whole("ann/part.zip/Takeout"), whole("ben/part.zip/Takeout"));
    for plain in [
        "takeout-001",
        "takeout-20250429T152021",
        "takeout-20250429x152021Z-1",
        "takeout-20250429T152021Zoo",
    ] {
        assert_eq!(whole(plain), Path::new(plain), "no export's name");
    }
}

#[test]
fn the_zips_of_one_export_are_found() {
    let folder = tempfile::tempdir().expect("temp");
    let names = [
        "takeout-20250429T152021Z-001.zip",
        "takeout-20250429T152021Z-002.zip",
        "takeout-20250430T152021Z-001.zip",
        "takeout-20250429T152021Z-003.txt",
        "photos.zip",
    ];
    for name in names {
        std::fs::write(folder.path().join(name), b"").expect("write");
    }
    let parts = |name: &str| parts_of_export(&folder.path().join(name));
    let alone = |name: &str| Parts { zips: vec![name.into()], missing: vec![] };
    let both = Parts { zips: vec![names[0].into(), names[1].into()], missing: vec![] };
    assert_eq!([parts(names[0]), parts(names[1])], [both.clone(), both]);
    for name in &names[2..] {
        assert_eq!(parts(name), alone(name));
    }
    let gone = "takeout-20250429T152021Z-1.zip";
    assert_eq!(parts_of_export(&folder.path().join("no").join(gone)), alone(gone));
}

#[test]
fn a_part_that_is_not_there_is_missed_if_a_later_one_is() {
    let folder = tempfile::tempdir().expect("temp");
    let missing = |parts: &[&str]| {
        let folder = tempfile::tempdir_in(folder.path()).expect("temp");
        let names: Vec<_> =
            parts.iter().map(|part| format!("takeout-20250429T152021Z{part}.zip")).collect();
        for name in &names {
            std::fs::write(folder.path().join(name), b"").expect("write");
        }
        parts_of_export(&folder.path().join(&names[0])).missing
    };
    assert_eq!(missing(&["-001", "-002"]), [0; 0]);
    assert_eq!(missing(&["-002", "-005", "-005 (1)"]), [1, 3, 4]);
    assert_eq!(missing(&["-1-001", "-1-003", "-2-001"]), [2]);
    assert_eq!(missing(&[""]), [0; 0]);
}

#[test]
fn the_bin_is_known_by_its_name_in_a_folder_of_photos() {
    let bin = |folder| is_bin(Path::new(folder));
    assert!(bin("Takeout/Google Photos/Trash") && bin("Takeout/Google Fotos/Papierkorb"));
    assert!(bin("Bin"));
    assert!(!bin("Takeout/Drive/Trash") && !bin("Takeout/Google Photos/Bin 2") && !bin(""));
}

#[test]
fn a_folders_export_is_the_nearest_above_it() {
    let export = |folder| export_of(Path::new(folder));
    assert_eq!(export("Takeout/ann/Takeout/Google Photos/Paris"), Path::new("Takeout/ann/Takeout"));
    assert_eq!(export("takeout-20250429t152021z/Photos"), Path::new("takeout-20250429t152021z"));
    assert_eq!(export("Photos/Paris"), Path::new(""));
}

#[test]
fn a_number_larger_than_any_export_has_parts_is_none_of_a_part() {
    let numbered = |name: &str| numbered(Path::new(name)).map(|(_, number)| number);
    assert_eq!(numbered("takeout-20250429T152021Z-9999.zip"), Some(9999));
    assert_eq!(numbered("takeout-20250429T152021Z-10000.zip"), None);
}
