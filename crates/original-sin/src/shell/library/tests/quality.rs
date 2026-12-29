use super::*;

fn judged(inbox: &Inbox) -> Result<sin_sight::quality::Qualities, String> {
    hear(inbox, |msg| match msg {
        Library::Judging(judging::Msg::Done(judged)) => Some(judged),
        _ => None,
    })
}

#[test]
fn what_was_judged_is_kept_in_the_cache() {
    let Some(portrait) = test_photo("portrait-a.jpg") else { return };
    let (root, cache) = (tempfile::tempdir().expect("root"), tempfile::tempdir().expect("cache"));
    std::fs::write(root.path().join("a.jpg"), portrait).expect("photo");
    let content = ContentHash::from_bytes([15; 32]);
    let photos = vec![(PathBuf::from("a.jpg"), content)];
    let known = sin_sight::quality::Qualities::default();
    let judging = Judging { root: root.path().into(), photos, known };
    let (post, inbox) = post();
    judge_into(judging, (Some(cache.path()), &Cancel::default()), &post);
    let saved = sin_sight::quality::Qualities::load(cache.path()).get(content);
    assert!(saved.is_some_and(|quality| quality.faces == 1 && !quality.is_blurry()), "{saved:?}");
    assert!(judged(&inbox).is_ok_and(|judged| !judged.needs(content)));
}

#[test]
fn judging_runs_in_the_background() {
    let root = tempfile::tempdir().expect("root");
    let judging = Judging {
        root: root.path().into(),
        photos: vec![],
        known: sin_sight::quality::Qualities::default(),
    };
    let (post, inbox) = post();
    run_here(Cmd::Judge(judging), post);
    assert!(judged(&inbox).is_ok());
}

#[test]
fn lens_profiles_are_looked_for_in_the_background() {
    let root = tempfile::tempdir().expect("temp");
    photo(root.path(), "a.png");
    let (post, inbox) = post();
    let ask = Cmd::FindLensProfiles { root: root.path().into(), photos: vec![("a.png".into(), 2)] };
    run_here(ask, post);
    let found = hear(&inbox, |msg| match msg {
        Library::Retouch(retouch::Msg::LensProfiles(found)) => Some(found),
        _ => None,
    });
    let [((path, copy), found)] = &found[..] else { panic!("{found:?}") };
    assert_eq!((path.to_str(), *copy), (Some("a.png"), 2));
    assert!(found.is_err(), "a picture with no camera details has no profile");
}

#[test]
fn a_cache_that_cannot_be_written_is_told_after_what_was_found() {
    let (root, cache) = (tempfile::tempdir().expect("root"), tempfile::tempdir().expect("cache"));
    let no_folder = cache.path().join("a file");
    std::fs::write(&no_folder, "in the way").expect("file");
    let known = sin_sight::quality::Qualities::default();
    let judging = Judging { root: root.path().into(), photos: vec![], known };
    let (post, inbox) = post();
    judge_into(judging, (Some(&no_folder), &Cancel::default()), &post);
    assert!(judged(&inbox).is_ok());
    let why = tool(&inbox, |msg| match msg {
        tools::Msg::Unkept(why) => Some(why),
        _ => None,
    });
    assert_ne!(why, "");
}

#[test]
fn how_photos_look_is_added_to_what_the_cache_knows() {
    let cache = tempfile::tempdir().expect("cache");
    let content = ContentHash::from_bytes([1; 32]);
    let saved =
        remember(Some(cache.path().into()), |known| known.see_pictures([(content, content)]));
    assert!(saved.is_some_and(|saved| saved.is_ok()));
    assert_ne!(Looks::load(cache.path()), Looks::default());
    assert!(remember(None, |_| ()).is_none());
    let blocked = cache.path().join("a file");
    std::fs::write(&blocked, "in the way").expect("file");
    assert!(remember(Some(blocked), |_| ()).is_some_and(|saved| saved.is_err()));
}

#[test]
fn the_picture_of_each_photo_is_told() {
    let root = tempfile::tempdir().expect("root");
    std::fs::write(root.path().join("a.jpg"), "a photo").expect("photo");
    let content = ContentHash::from_bytes([16; 32]);
    let photos = vec![(PathBuf::from("a.jpg"), content)];
    let (post, inbox) = post();
    run_here(Cmd::ReadPictures(alikes::Reading { root: root.path().into(), photos }), post);
    let found = hear(&inbox, |msg| match msg {
        Library::Alikes(alikes::Msg::Pictures(found)) => Some(found),
        _ => None,
    });
    assert_eq!(found, [(content, content)]);
}
