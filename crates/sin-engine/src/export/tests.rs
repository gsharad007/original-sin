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
fn the_zips_of_one_export_are_counted() {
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
    let counted = names.map(|name| zips_of_export(&folder.path().join(name)));
    assert_eq!(counted, [2, 2, 1, 1, 1]);
    assert_eq!(zips_of_export(&folder.path().join("no/takeout-20250429T152021Z-1.zip")), 1);
}

#[test]
fn a_folders_export_is_the_nearest_above_it() {
    let export = |folder| export_of(Path::new(folder));
    assert_eq!(export("Takeout/ann/Takeout/Google Photos/Paris"), Path::new("Takeout/ann/Takeout"));
    assert_eq!(export("takeout-20250429t152021z/Photos"), Path::new("takeout-20250429t152021z"));
    assert_eq!(export("Photos/Paris"), Path::new(""));
}
