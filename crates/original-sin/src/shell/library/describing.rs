//! Looking at photos to search them by description, and reading what is
//! typed, both with the CLIP model downloaded once into the cache.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};

use sin_clip::{Reader, Seer};
use sin_cloud::http::Transport;
use sin_engine::Cancel;
use sin_sight::points::Points;

use super::super::{Post, cache_folder, detach};
use super::downloading::Downloading;
use crate::app::library::describe::{Look, Msg};
use crate::app::tasks::Kind;

/// Where the model and its vocabulary are, if they were downloaded.
pub(crate) type Find = fn() -> Option<(PathBuf, PathBuf)>;

/// The model files in the app's cache, if they are there.
pub(crate) fn in_cache() -> Option<(PathBuf, PathBuf)> {
    cache_folder().and_then(|cache| sin_cloud::models::clip(&cache))
}

/// Looks at the photos, downloading the model the first time.
pub(super) fn look(look: Look, (web, cancel): (&dyn Transport, &Cancel), post: &Post) {
    let cache = cache_folder();
    let model = (Kind::Learn, sin_cloud::models::CLIP_MEGABYTES);
    let seer = seer(&Downloading::new((web, cancel), post, model), cache.as_deref());
    look_with(look, seer, (cache.as_deref(), cancel), post);
}

/// Looks at the photos and keeps their points in the cache, with those
/// from earlier runs.
pub(super) fn look_with(
    Look { root, photos }: Look,
    seer: Result<Seer, String>,
    (cache, cancel): (Option<&Path>, &Cancel),
    post: &Post,
) {
    let report = post.progress(Kind::Learn);
    let found = seer.and_then(|seer| {
        sin_sight::points::find_points(&root, &photos, (&seer, cache), cancel, &report)
    });
    let mut saved = None;
    let learnt = found.map(|found| {
        let mut known = cache.map(Points::load).unwrap_or_default();
        known.extend(found);
        saved = cache.map(|cache| known.save(cache));
        known
    });
    post.send(Msg::Learnt(learnt));
    super::tell_unkept(saved, post);
}

/// The picture half of the model, downloaded once into the cache.
fn seer(web: &dyn Transport, cache: Option<&Path>) -> Result<Seer, String> {
    let cache = cache.ok_or("there is no folder to keep the model in")?;
    let (model, _) = sin_cloud::models::fetch_clip(web, cache).map_err(|error| {
        format!("The model that searches by description did not download ({error}).")
    })?;
    Seer::open(&model).map_err(|error| error.to_string())
}

/// Starts the worker that reads descriptions, and gives back the way to
/// ask it. It reads only the newest text asked for, loads the text half
/// of the model the first time, and lets go of it when asked with none.
pub(crate) fn reader(post: Post, find: Find) -> Sender<Option<String>> {
    let (ask, asked) = channel::<Option<String>>();
    detach(move || {
        let mut reader = None;
        while let Ok(first) = asked.recv() {
            match asked.try_iter().last().unwrap_or(first) {
                None => reader = None,
                Some(text) => match read(&mut reader, &text, find) {
                    Ok(point) => post.send(Msg::Read { text, point }),
                    Err(why) => post.send(Msg::Unread(why)),
                },
            }
        }
    });
    ask
}

fn read(reader: &mut Option<Reader>, text: &str, find: Find) -> Result<Vec<f32>, String> {
    if reader.is_none() {
        let (model, vocabulary) = find().ok_or(
            "First let the app look at the photos: Tools \u{203a} Learn to search by description.",
        )?;
        let words = std::fs::read(vocabulary).map_err(|error| error.to_string())?;
        *reader = Some(Reader::open(&model, &words).map_err(|error| error.to_string())?);
    }
    Ok(reader.as_ref().map(|reader| reader.read(text)).unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use sin_cloud::http::Failure;
    use sin_cloud::models;
    use sin_core::ContentHash;

    use super::*;
    use crate::shell::library::tests::test_photo;
    use crate::shell::tests::{Canned, Inbox, Library, hear, post};

    fn heard(inbox: &Inbox) -> Msg {
        hear(inbox, |msg| match msg {
            Library::Describe(msg) => Some(msg),
            _ => None,
        })
    }

    #[test]
    fn a_description_without_the_model_says_what_to_do_first() {
        let (post, inbox) = post();
        let ask = reader(post, || None);
        ask.send(Some("a dog".into())).expect("asked");
        let Msg::Unread(why) = heard(&inbox) else { panic!("unread") };
        assert!(why.contains("Learn to search by description"), "{why}");
        ask.send(None).expect("let go");
    }

    #[test]
    fn looking_offline_says_the_model_did_not_download() {
        let root = tempfile::tempdir().expect("temp");
        let (post, inbox) = post();
        let look = Look { root: root.path().into(), photos: vec![] };
        let offline = Canned::new(Err(Failure::Network("offline".into())));
        super::look(look, (offline.as_ref(), &Cancel::default()), &post);
        let Msg::Learnt(learnt) = heard(&inbox) else { panic!("learnt") };
        // WHY: a computer that downloaded the model before learns it offline
        if let Err(why) = learnt {
            assert!(why.contains("did not download"), "{why}");
        }
        let cache = tempfile::tempdir().expect("cache");
        let offline = offline.as_ref();
        let why = |cache| seer(offline, cache).err().unwrap_or_default();
        assert!(why(Some(cache.path())).contains("did not download"));
        assert!(why(None).contains("no folder"));
        assert_eq!(in_cache().is_some(), cache_folder().and_then(|c| models::clip(&c)).is_some());
    }

    /// With the real model, when `SIN_CLIP_MODEL` and `SIN_CLIP_VOCABULARY`
    /// name its files.
    fn real() -> Option<(PathBuf, PathBuf)> {
        let model = std::env::var_os("SIN_CLIP_MODEL")?;
        Some((model.into(), std::env::var_os("SIN_CLIP_VOCABULARY")?.into()))
    }

    /// A library of the test photo of an astronaut, looked at with the
    /// model in `cache`; the point it was given, or `None` without it.
    fn astronaut_looked_at(
        files: &(PathBuf, PathBuf),
        cache: &Path,
        post: &Post,
    ) -> Option<ContentHash> {
        let astronaut = test_photo("astronaut.jpg")?;
        let root = tempfile::tempdir().expect("root");
        std::fs::write(root.path().join("a.jpg"), astronaut).expect("photo");
        let content = ContentHash::from_bytes([13; 32]);
        let look = Look { root: root.path().into(), photos: vec![("a.jpg".into(), content)] };
        let seer = seer(kept(files, cache).as_ref(), Some(cache));
        look_with(look, seer, (Some(cache), &Cancel::default()), post);
        Some(content)
    }

    #[test]
    fn photos_looked_at_are_kept_and_descriptions_read() {
        let Some(files) = real() else { return };
        let cache = tempfile::tempdir_in(files.0.parent().expect("folder")).expect("cache");
        let (post, inbox) = post();
        let Some(content) = astronaut_looked_at(&files, cache.path(), &post) else { return };
        assert!(!Points::load(cache.path()).needs(content), "kept in the cache");
        assert!(matches!(heard(&inbox), Msg::Learnt(Ok(points)) if points.len() == 1));
        let ask = reader(post, real);
        ask.send(Some("an astronaut".into())).expect("asked");
        let Msg::Read { text, point } = heard(&inbox) else { panic!("read") };
        let alike = Points::load(cache.path()).get(content).map(|p| p.likeness(&point));
        assert_eq!(text, "an astronaut");
        assert!(alike.is_some_and(|alike| alike > 0.2), "{alike:?}");
        ask.send(Some("a bowl of soup".into())).expect("asked again");
        let Msg::Read { text, .. } = heard(&inbox) else { panic!("read again") };
        assert_eq!(text, "a bowl of soup", "the loaded model is used again");
    }

    /// The real model put in the cache as if it had downloaded, and a
    /// transport that must not be needed. The cache is beside the model,
    /// so that its files can be linked rather than copied.
    fn kept((model, vocabulary): &(PathBuf, PathBuf), cache: &Path) -> std::sync::Arc<Canned> {
        let (model_file, vocabulary_file) = models::clip_files(cache);
        std::fs::create_dir_all(model_file.parent().expect("folder")).expect("models");
        std::fs::hard_link(model, model_file).expect("model kept");
        std::fs::copy(vocabulary, vocabulary_file).expect("vocabulary kept");
        Canned::new(Err(Failure::Network("offline".into())))
    }
}
