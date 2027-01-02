//! Reading the words written in photos, with the two text models
//! downloaded once into the cache.

use std::path::Path;

use sin_cloud::http::Transport;
use sin_engine::Cancel;
use sin_imaging::kept::Kept as _;
use sin_text::Reader;

use super::super::{Post, cache_folder};
use super::downloading::Downloading;
use crate::app::library::writing::{Msg, Reading};
use crate::app::tasks::Kind;

/// Reads the photos, downloading the models the first time.
pub(super) fn read(reading: Reading, (web, cancel): (&dyn Transport, &Cancel), post: &Post) {
    let cache = cache_folder();
    let models = (Kind::Writing, sin_cloud::models::TEXT_MEGABYTES);
    let reader = reader(&Downloading::new((web, cancel), post, models), cache.as_deref());
    read_with(reading, reader, (cache.as_deref(), cancel), post);
}

/// Reads the photos and keeps their words in the cache, with those from
/// earlier runs.
fn read_with(
    Reading { root, photos, mut known }: Reading,
    reader: Result<Reader, String>,
    (cache, cancel): (Option<&Path>, &Cancel),
    post: &Post,
) {
    let report = post.progress(Kind::Writing);
    let read = reader.and_then(|reader| {
        sin_sight::writing::read_writing(&root, &photos, &reader, cancel, &report)
    });
    let mut saved = None;
    let read = read.map(|read| {
        known.extend(read);
        saved = cache.map(|cache| known.save(cache));
        known
    });
    post.send(Msg::Done(read));
    super::tell_unkept(saved, post);
}

/// The text models, downloaded once into the cache.
fn reader(web: &dyn Transport, cache: Option<&Path>) -> Result<Reader, String> {
    let cache = cache.ok_or("there is no folder to keep the models in")?;
    let (finder, reader) = sin_cloud::models::fetch_text_models(web, cache).map_err(|error| {
        format!("The models that read text in photos did not download ({error}).")
    })?;
    let bytes = |file| std::fs::read(file).map_err(|error| error.to_string());
    Reader::from_bytes(&bytes(finder)?, &bytes(reader)?).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use sin_cloud::http::Failure;
    use sin_cloud::models;
    use sin_core::ContentHash;
    use sin_sight::writing::Writing;

    use super::*;
    use crate::shell::tests::{Canned, Inbox, Library, hear, post};

    fn heard(inbox: &Inbox) -> Result<Writing, String> {
        hear(inbox, |msg| match msg {
            Library::Writing(Msg::Done(read)) => Some(read),
            _ => None,
        })
    }

    #[test]
    fn reading_offline_says_the_models_did_not_download() {
        let root = tempfile::tempdir().expect("temp");
        let (post, inbox) = post();
        let reading =
            Reading { root: root.path().into(), photos: vec![], known: Writing::default() };
        let offline = Canned::new(Err(Failure::Network("offline".into())));
        super::read(reading, (offline.as_ref(), &Cancel::default()), &post);
        // WHY: a computer that downloaded the models before reads offline
        if let Err(why) = heard(&inbox) {
            assert!(why.contains("did not download"), "{why}");
        }
        let cache = tempfile::tempdir().expect("cache");
        let offline = offline.as_ref();
        let why = |cache| reader(offline, cache).err().unwrap_or_default();
        assert!(why(Some(cache.path())).contains("did not download"));
        assert!(why(None).contains("no folder"));
    }

    /// With the real models, when `SIN_TEXT_FINDER` and `SIN_TEXT_READER`
    /// name their files.
    fn real() -> Option<(PathBuf, PathBuf)> {
        let finder = std::env::var_os("SIN_TEXT_FINDER")?;
        Some((finder.into(), std::env::var_os("SIN_TEXT_READER")?.into()))
    }

    #[test]
    fn what_was_read_is_kept_in_the_cache() {
        let Some((finder, model)) = real() else { return };
        let Some(sign) = super::super::tests::test_photo("sign.jpg") else { return };
        let cache = tempfile::tempdir().expect("cache");
        let (finder_file, model_file) = models::text_files(cache.path());
        std::fs::create_dir_all(finder_file.parent().expect("folder")).expect("models");
        std::fs::copy(finder, finder_file).expect("finder kept");
        std::fs::copy(model, model_file).expect("reader kept");
        let offline = Canned::new(Err(Failure::Network("offline".into())));
        let reader = reader(offline.as_ref(), Some(cache.path()));
        let root = tempfile::tempdir().expect("root");
        std::fs::write(root.path().join("a.jpg"), sign).expect("photo");
        let content = ContentHash::from_bytes([14; 32]);
        let photos = vec![("a.jpg".into(), content)];
        let reading = Reading { root: root.path().into(), photos, known: Writing::default() };
        let (post, inbox) = post();
        read_with(reading, reader, (Some(cache.path()), &Cancel::default()), &post);
        assert!(Writing::load(cache.path()).words(content).contains(&"bread".to_owned()));
        assert!(heard(&inbox).is_ok_and(|read| !read.needs(content)));
    }
}
