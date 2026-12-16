use image::{ImageFormat, Rgb, RgbImage};
use sin_catalog::{Albums, Develop, Meta, Rating, Rotation};
use sin_cloud::http::Failure;
use sin_core::ContentHash;
use sin_library::export::Format;
use sin_library::organise::Job;
use sin_library::watermark::{Corner, Watermark};

use super::writer::{Save, save};
use super::*;
use crate::app::Msg;
use crate::app::library::{edit, organise as organising};
use crate::shell::tests::{Canned, post, wait_for};

fn photo(folder: &Path, name: &str) {
    let mut bytes = std::io::Cursor::new(Vec::new());
    RgbImage::from_fn(32, 24, |x, y| {
        Rgb([u8::try_from(x * 7).unwrap_or(0), u8::try_from(y * 9).unwrap_or(0), 40])
    })
    .write_to(&mut bytes, ImageFormat::Png)
    .expect("png");
    std::fs::write(folder.join(name), bytes.into_inner()).expect("photo");
}

fn finished(inbox: &std::sync::mpsc::Receiver<Msg>) -> String {
    wait_for(inbox, |msg| match msg {
        Msg::Library(crate::app::library::Msg::Tool(tools::Msg::Finished(_, notice))) => {
            Some(notice)
        }
        _ => None,
    })
}

#[test]
fn export_writes_copies_and_says_how_many() {
    let (root, out) = (tempfile::tempdir().expect("temp"), tempfile::tempdir().expect("temp"));
    photo(root.path(), "a.png");
    let (post, inbox) = post();
    let items = vec![ExportItem {
        relative: "a.png".into(),
        rotation: Rotation::quarter_turns(1),
        develop: Develop::default(),
        file_name: "a.jpg".into(),
        xmp: None,
    }];
    let options = ExportOptions {
        folder: out.path().into(),
        longest_side: Some(16),
        format: Format::Jpeg { quality: 80 },
        watermark: Some(Watermark { text: "\u{a9} Ada".into(), corner: Corner::TopLeft }),
    };
    let export = Cmd::Export { root: root.path().into(), items, options };
    run(export, post, Cancel::default(), Canned::new(Ok(vec![])));
    assert!(finished(&inbox).starts_with("Exported 1 of 1"));
    assert!(out.path().join("a.jpg").exists());
}

#[test]
fn contact_sheets_are_saved_page_by_page() {
    let (root, out) = (tempfile::tempdir().expect("temp"), tempfile::tempdir().expect("temp"));
    photo(root.path(), "a.png");
    let (post, inbox) = post();
    let items = vec![SheetItem {
        relative: "a.png".into(),
        content: ContentHash::from_bytes([1; 32]),
        rotation: Rotation::default(),
        develop: Develop::default(),
    }];
    run(
        Cmd::Sheet { root: root.path().into(), items, folder: out.path().into() },
        post,
        Cancel::default(),
        Canned::new(Ok(vec![])),
    );
    assert!(finished(&inbox).starts_with("Saved 1 contact sheets"));
    assert!(out.path().join("contact-sheet-01.jpg").exists());
}

#[test]
fn looks_are_worked_out_for_photos() {
    let root = tempfile::tempdir().expect("temp");
    photo(root.path(), "a.png");
    let (post, inbox) = post();
    let photos = vec![(PathBuf::from("a.png"), ContentHash::from_bytes([2; 32]))];
    run(
        Cmd::Analyse { root: root.path().into(), photos },
        post,
        Cancel::default(),
        Canned::new(Ok(vec![])),
    );
    let found = wait_for(&inbox, |msg| match msg {
        Msg::Library(crate::app::library::Msg::Tool(tools::Msg::Looks(found))) => Some(found),
        _ => None,
    });
    assert_eq!(found.map(|f| f.len()), Ok(1));
}

#[test]
fn picasa_files_are_read_in_the_background() {
    let root = tempfile::tempdir().expect("temp");
    std::fs::write(root.path().join(".picasa.ini"), "[a.jpg]\nstar=yes\n").expect("ini");
    let (post, inbox) = post();
    run(
        Cmd::ReadPicasa { root: root.path().into() },
        post,
        Cancel::default(),
        Canned::new(Ok(vec![])),
    );
    let found = wait_for(&inbox, |msg| match msg {
        Msg::Library(crate::app::library::Msg::Tool(tools::Msg::Picasa(found))) => Some(found),
        _ => None,
    });
    assert_eq!(found.folders, 1);
}

#[test]
fn place_names_report_a_failed_download() {
    let (post, inbox) = post();
    places(Canned::new(Err(Failure::Network("offline".into()))).as_ref(), &post);
    let found = wait_for(&inbox, |msg| match msg {
        Msg::Library(crate::app::library::Msg::Tool(tools::Msg::Places(found))) => Some(found),
        _ => None,
    });
    let cached = cache_folder().is_some_and(|cache| sin_cloud::places::load(&cache).is_some());
    assert!(cached || found.is_err());
}

#[test]
fn tracks_are_read_from_gpx_files() {
    let folder = tempfile::tempdir().expect("temp");
    let file = folder.path().join("walk.gpx");
    std::fs::write(&file, r#"<gpx><trk><trkseg><trkpt lat="1" lon="2"><time>2024-01-01T00:00:00Z</time></trkpt></trkseg></trk></gpx>"#)
        .expect("gpx");
    assert_eq!(read_track(&file).map(|t| t.points().len()), Ok(1));
    assert!(read_track(&folder.path().join("gone.gpx")).is_err());
}

#[test]
fn location_histories_are_read_from_json_and_joined_with_tracks() {
    let folder = tempfile::tempdir().expect("temp");
    let walk = folder.path().join("walk.gpx");
    std::fs::write(&walk, r#"<gpx><trk><trkseg><trkpt lat="1" lon="2"><time>2024-01-01T00:00:00Z</time></trkpt></trkseg></trk></gpx>"#)
        .expect("gpx");
    let history = folder.path().join("Records.JSON");
    std::fs::write(&history, r#"{"locations": [{"latitudeE7": 10000000, "longitudeE7": 20000000, "timestamp": "2024-01-02T00:00:00Z"}]}"#)
        .expect("json");
    let both = read_tracks(&[walk, history.clone()]).expect("tracks");
    assert_eq!(both.points().len(), 2);
    std::fs::write(&history, "{not json").expect("json");
    let refused = read_tracks(&[history]).expect_err("bad json");
    assert!(refused.contains("Records.JSON"), "{refused}");
}

#[test]
fn a_failed_sidecar_write_names_the_photo() {
    let folder = tempfile::tempdir().expect("temp");
    std::fs::create_dir(folder.path().join("a.jpg.xmp")).expect("blocker");
    let result = save(Save::Meta(folder.path().into(), vec![("a.jpg".into(), 0, Meta::default())]));
    assert!(result.is_err_and(|why| why.contains("a.jpg")));
    std::fs::write(folder.path().join("file"), b"x").expect("file");
    let albums = save(Save::Albums(folder.path().join("file"), Albums::default()));
    assert!(albums.is_err());
}

#[test]
fn details_read_the_file_and_a_histogram_of_its_thumbnail() {
    let root = tempfile::tempdir().expect("temp");
    photo(root.path(), "a.png");
    let (post, inbox) = post();
    let content = ContentHash::from_bytes([7; 32]);
    let develop =
        Develop { finish: sin_catalog::develop::Finish::BlackWhite, ..Develop::default() };
    let ask = Cmd::Details { root: root.path().into(), path: "a.png".into(), content, develop };
    run(ask, post, Cancel::default(), Canned::new(Ok(vec![])));
    let details = wait_for(&inbox, |msg| match msg {
        Msg::Library(crate::app::library::Msg::Tool(tools::Msg::Details(found))) => Some(found),
        _ => None,
    });
    assert!(
        details.fields.iter().any(|(label, value)| label == "Pixels" && value == "32 \u{d7} 24")
    );
    let histogram = details.histogram.expect("histogram");
    let pixels = histogram.luma.iter().sum::<u32>();
    assert!(pixels > 0 && pixels == histogram.red.iter().sum::<u32>());
    assert_eq!(histogram.red, histogram.blue, "drawn from the edited, grey thumbnail");
}

#[test]
fn a_colour_is_sampled_from_the_photo_for_its_white_balance() {
    let root = tempfile::tempdir().expect("temp");
    photo(root.path(), "a.png");
    let (post, inbox) = post();
    let ask = Cmd::Sample { root: root.path().into(), path: "a.png".into(), point: (0.5, 0.5) };
    run(ask, post, Cancel::default(), Canned::new(Ok(vec![])));
    let (path, colour) = wait_for(&inbox, |msg| match msg {
        Msg::Library(crate::app::library::Msg::Retouch(
            crate::app::library::retouch::Msg::Sampled { path, colour },
        )) => Some((path, colour)),
        _ => None,
    });
    let [red, green, blue] = colour.expect("on the photo");
    assert_eq!(path, std::path::Path::new("a.png"));
    assert!((red - 112.0).abs() < 8.0 && (green - 108.0).abs() < 8.0, "{red} {green}");
    assert!((blue - 40.0).abs() < 1.0);
}

#[test]
fn red_eyes_are_looked_for_in_the_background() {
    let root = tempfile::tempdir().expect("temp");
    photo(root.path(), "a.png");
    let (post, inbox) = post();
    let ask = Cmd::FindRedEyes { root: root.path().into(), path: "a.png".into(), turns: 1 };
    run(ask, post, Cancel::default(), Canned::new(Ok(vec![])));
    let (path, found) = wait_for(&inbox, |msg| match msg {
        Msg::Library(crate::app::library::Msg::Retouch(
            crate::app::library::retouch::Msg::RedEyes { path, found },
        )) => Some((path, found)),
        _ => None,
    });
    assert_eq!((path.to_str(), found), (Some("a.png"), Ok(vec![])), "no faces, no red eyes");
}

fn faces_message(inbox: &std::sync::mpsc::Receiver<Msg>) -> faces::Msg {
    wait_for(inbox, |msg| match msg {
        Msg::Library(crate::app::library::Msg::Faces(found)) => Some(found),
        _ => None,
    })
}

#[test]
fn faces_are_found_even_without_the_recognition_model() {
    let root = tempfile::tempdir().expect("temp");
    let astronaut = include_bytes!("../../../../sin-faces/tests/fixtures/astronaut.jpg");
    std::fs::write(root.path().join("a.jpg"), astronaut).expect("photo");
    let (post, inbox) = post();
    let content = ContentHash::from_bytes([9; 32]);
    let photos = vec![(PathBuf::from("a.jpg"), content)];
    let hunt =
        Hunt { root: root.path().into(), photos, known: sin_library::faces::Faces::default() };
    let offline = Canned::new(Err(Failure::Network("offline".into())));
    run(Cmd::FindFaces(hunt), post, Cancel::default(), offline);
    let faces::Msg::Found(Ok(Search { index, note })) = faces_message(&inbox) else {
        panic!("no faces")
    };
    let found = index.get(content).expect("searched");
    assert_eq!(found.faces.len(), 1);
    let model = cache_folder().and_then(|cache| sin_cloud::models::face_model(&cache));
    assert_eq!(found.recognised, model.is_some());
    assert_eq!(note.is_some(), model.is_none(), "{note:?}");
}

#[test]
fn faces_are_grouped_in_the_background() {
    let (post, inbox) = post();
    let values: Vec<f32> = (0..128_u8).map(|i| f32::from(i).sin()).collect();
    let signature = sin_faces::Signature::new(&values).expect("signature");
    let candidates: Vec<_> = ["a.jpg", "b.jpg"]
        .into_iter()
        .map(|photo| Candidate {
            photo: photo.into(),
            area: sin_catalog::Area { x: 5000, y: 5000, w: 1000, h: 1000 },
            signature: signature.clone(),
            name: None,
            apart: false,
        })
        .collect();
    run(Cmd::GroupFaces(candidates), post, Cancel::default(), Canned::new(Ok(vec![])));
    let faces::Msg::Grouped(groups) = faces_message(&inbox) else { panic!("not grouped") };
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].faces.len(), 2);
}

fn organised(inbox: &std::sync::mpsc::Receiver<Msg>) -> Vec<organise::Outcome> {
    wait_for(inbox, |msg| match msg {
        Msg::Library(crate::app::library::Msg::Organise(organising::Msg::Done(outcomes))) => {
            Some(outcomes)
        }
        _ => None,
    })
}

#[test]
fn the_writer_moves_photos_with_their_sidecars_in_turn() {
    let root = tempfile::tempdir().expect("temp");
    photo(root.path(), "a.png");
    let (post, inbox) = post();
    let writer = Writer::start(post);
    let meta = Meta { favorite: true, ..Meta::default() };
    writer.write(root.path().into(), vec![("a.png".into(), 0, meta)]);
    writer.organise(root.path().into(), Job::Relocate(vec![("a.png".into(), "trip/a.png".into())]));
    assert_eq!(organised(&inbox), [("a.png".into(), Ok(()))]);
    assert!(root.path().join("trip/a.png").is_file());
    assert!(root.path().join("trip/a.png.xmp").is_file(), "the sidecar went too");
    assert!(!root.path().join("a.png").exists());
}

#[test]
fn the_writer_bins_photos_through_the_trash_it_is_given() {
    fn refuse(files: &[PathBuf]) -> Result<(), String> {
        Err(format!("kept {}", files.len()))
    }
    let root = tempfile::tempdir().expect("temp");
    photo(root.path(), "a.png");
    let (post, inbox) = post();
    Writer::binning(post, refuse).organise(root.path().into(), Job::Trash(vec!["a.png".into()]));
    assert_eq!(organised(&inbox), [("a.png".into(), Err("kept 1".to_owned()))]);
    assert!(root.path().join("a.png").is_file());
}

fn saved(inbox: &std::sync::mpsc::Receiver<Msg>) -> Result<usize, String> {
    wait_for(inbox, |msg| match msg {
        Msg::Library(crate::app::library::Msg::Edit(edit::Msg::Saved(result))) => Some(result),
        _ => None,
    })
}

#[test]
fn the_writer_keeps_corrected_guesses_in_the_cache_in_turn() {
    let cache = tempfile::tempdir().expect("temp");
    let (post, inbox) = post();
    let writer = Writer::start(post);
    let content = ContentHash::from_bytes([4; 32]);
    let mut things = sin_library::things::Things::default();
    things.extend([(content, vec![sin_things::Seen { word: "dog".into(), sure: 90 }])]);
    writer.cache(Kept::Things(things.clone()), Some(cache.path().into()));
    let mut faces = sin_library::faces::Faces::default();
    faces.extend([(content, sin_library::faces::Searched::default())]);
    writer.cache(Kept::Faces(faces.clone()), Some(cache.path().into()));
    writer.cache(Kept::Faces(faces.clone()), None);
    assert_eq!([saved(&inbox), saved(&inbox), saved(&inbox)], [Ok(0), Ok(0), Ok(0)]);
    assert_eq!(sin_library::things::Things::load(cache.path()), things);
    assert_eq!(sin_library::faces::Faces::load(cache.path()), faces);
    let blocked = cache.path().join("a file");
    std::fs::write(&blocked, b"not a folder").expect("file");
    writer.cache(Kept::Things(things), Some(blocked.join("cache")));
    assert!(saved(&inbox).is_err_and(|why| why.starts_with("what photos show")));
    writer.cache(Kept::Faces(faces), Some(blocked.join("cache")));
    assert!(saved(&inbox).is_err_and(|why| why.starts_with("faces")));
}

#[test]
fn the_writer_writes_details_into_photos_and_names_those_it_could_not() {
    let folder = tempfile::tempdir().expect("temp");
    let scans = folder.path().join("scans");
    let (post, inbox) = post();
    let writer = Writer::start(post);
    photo(folder.path(), "a.png");
    photo(folder.path(), "b.png");
    let meta = sin_catalog::Meta { rating: Rating::new(4).expect("stars"), ..Default::default() };
    let item = |name: &str| (PathBuf::from(name), ContentHash::from_bytes([1; 32]), meta.clone());
    let root = folder.path().to_path_buf();
    writer.write_into(root.clone(), vec![item("a.png"), item("b.png")], Some(scans.clone()));
    assert_eq!(saved(&inbox), Ok(2));
    let written = std::fs::read(folder.path().join("a.png")).expect("photo");
    assert!(written.windows(10).any(|bytes| bytes == b"xmp:Rating"));
    writer.write_into(root.clone(), vec![item("a.png"), item("gone.png")], Some(scans));
    assert!(saved(&inbox).is_err_and(|why| why.starts_with("into the photo ")));
    writer.write_into(root, vec![item("gone.png"), item("lost.png")], None);
    assert!(saved(&inbox).is_err_and(|why| why.starts_with("into 2 photos, such as ")));
}

#[test]
fn things_are_named_once_the_model_is_here() {
    let root = tempfile::tempdir().expect("temp");
    let astronaut = include_bytes!("../../../../sin-faces/tests/fixtures/astronaut.jpg");
    std::fs::write(root.path().join("a.jpg"), astronaut).expect("photo");
    let (post, inbox) = post();
    let content = ContentHash::from_bytes([11; 32]);
    let photos = vec![(PathBuf::from("a.jpg"), content)];
    let known = sin_library::things::Things::default();
    let hunt = things::Hunt { root: root.path().into(), photos, known };
    let offline = Canned::new(Err(Failure::Network("offline".into())));
    run(Cmd::FindThings(hunt), post, Cancel::default(), offline);
    let found = wait_for(&inbox, |msg| match msg {
        Msg::Library(crate::app::library::Msg::Things(things::Msg::Found(found))) => Some(found),
        _ => None,
    });
    match found {
        Ok(index) => {
            assert_eq!(index.words(content).first().map(String::as_str), Some("space shuttle"));
        }
        Err(why) => assert!(why.contains("did not download"), "{why}"),
    }
}

#[test]
fn what_was_named_is_kept_in_the_cache() {
    let Some(model) = std::env::var_os("SIN_THINGS_MODEL") else { return };
    let namer = Namer::from_bytes(&std::fs::read(model).expect("model")).expect("loads");
    let (root, cache) = (tempfile::tempdir().expect("root"), tempfile::tempdir().expect("cache"));
    let astronaut = include_bytes!("../../../../sin-faces/tests/fixtures/astronaut.jpg");
    std::fs::write(root.path().join("a.jpg"), astronaut).expect("photo");
    let content = ContentHash::from_bytes([12; 32]);
    let photos = vec![(PathBuf::from("a.jpg"), content)];
    let known = sin_library::things::Things::default();
    let hunt = things::Hunt { root: root.path().into(), photos, known };
    let (post, inbox) = post();
    name_things(hunt, Ok(namer), (Some(cache.path()), &Cancel::default()), &post);
    let saved = sin_library::things::Things::load(cache.path());
    assert_eq!(saved.words(content).first().map(String::as_str), Some("space shuttle"));
    assert!(
        inbox
            .try_iter()
            .any(|msg| matches!(msg, Msg::Library(crate::app::library::Msg::Things(_))))
    );
}

#[test]
fn what_was_judged_is_kept_in_the_cache() {
    let (root, cache) = (tempfile::tempdir().expect("root"), tempfile::tempdir().expect("cache"));
    let portrait = include_bytes!("../../../../sin-faces/tests/fixtures/portrait-a.jpg");
    std::fs::write(root.path().join("a.jpg"), portrait).expect("photo");
    let content = ContentHash::from_bytes([15; 32]);
    let photos = vec![(PathBuf::from("a.jpg"), content)];
    let known = sin_library::quality::Qualities::default();
    let judging = Judging { root: root.path().into(), photos, known };
    let (post, inbox) = post();
    judge_into(judging, (Some(cache.path()), &Cancel::default()), &post);
    let saved = sin_library::quality::Qualities::load(cache.path()).get(content);
    assert!(saved.is_some_and(|quality| quality.faces == 1 && !quality.is_blurry()), "{saved:?}");
    let heard = wait_for(&inbox, |msg| match msg {
        Msg::Library(crate::app::library::Msg::Judging(judging::Msg::Done(judged))) => Some(judged),
        _ => None,
    });
    assert!(heard.is_ok_and(|judged| !judged.needs(content)));
}

#[test]
fn judging_runs_in_the_background() {
    let root = tempfile::tempdir().expect("root");
    let judging = Judging {
        root: root.path().into(),
        photos: vec![],
        known: sin_library::quality::Qualities::default(),
    };
    let (post, inbox) = post();
    run(Cmd::Judge(judging), post, Cancel::default(), Canned::new(Ok(vec![])));
    let heard = wait_for(&inbox, |msg| match msg {
        Msg::Library(crate::app::library::Msg::Judging(judging::Msg::Done(judged))) => Some(judged),
        _ => None,
    });
    assert!(heard.is_ok());
}

#[test]
fn lens_profiles_are_looked_for_in_the_background() {
    let root = tempfile::tempdir().expect("temp");
    photo(root.path(), "a.png");
    let (post, inbox) = post();
    let ask = Cmd::FindLensProfiles { root: root.path().into(), photos: vec![("a.png".into(), 2)] };
    run(ask, post, Cancel::default(), Canned::new(Ok(vec![])));
    let found = wait_for(&inbox, |msg| match msg {
        Msg::Library(crate::app::library::Msg::Retouch(
            crate::app::library::retouch::Msg::LensProfiles(found),
        )) => Some(found),
        _ => None,
    });
    let [((path, copy), found)] = &found[..] else { panic!("{found:?}") };
    assert_eq!((path.to_str(), *copy), (Some("a.png"), 2));
    assert!(found.is_err(), "a picture with no camera details has no profile");
}
