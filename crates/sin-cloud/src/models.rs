//! The models that recognise faces, name what photos show, compare them
//! with descriptions and read the text in them.
//!
//! Each is downloaded once on request into the cache and checked against
//! the hash it was published with. Only the models come down; no photo
//! goes up.

use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::http::{Failure, Request, Transport};

/// SFace (Apache-2.0) from the OpenCV model zoo, pinned to one commit.
pub const FACE_MODEL: &str = "https://media.githubusercontent.com/media/opencv/opencv_zoo/\
        48b10fa505aeb51fbd127fc60a5c660040e823b7/models/face_recognition_sface/\
        face_recognition_sface_2021dec.onnx";
const FACE_MODEL_SHA256: &str = "0ba9fbfa01b5270c96627c4ef784da859931e02f04419c829e83484087c34e79";
const FACE_MODEL_BYTES: u64 = 38_696_353;
/// How big the download is, for telling the user before it starts.
pub const FACE_MODEL_MEGABYTES: u64 = FACE_MODEL_BYTES.div_ceil(1_000_000);

/// PP-ResNet50 (Apache-2.0) from the OpenCV model zoo, pinned to the same
/// commit, which names what photos show.
pub const THINGS_MODEL: &str = "https://media.githubusercontent.com/media/opencv/opencv_zoo/\
        48b10fa505aeb51fbd127fc60a5c660040e823b7/models/image_classification_ppresnet/\
        image_classification_ppresnet50_2022jan.onnx";
const THINGS_MODEL_SHA256: &str =
    "ad5486b0de6c2171ea4d28c734c2fb7c5f64fcdbd97180a0ef515cf4b766a405";
const THINGS_MODEL_BYTES: u64 = 102_567_035;
/// How big the download is, for telling the user before it starts.
pub const THINGS_MODEL_MEGABYTES: u64 = THINGS_MODEL_BYTES.div_ceil(1_000_000);

/// DB from PP-OCRv3 (Apache-2.0), from the OpenCV model zoo at the same
/// commit, which finds where text is in a photo.
const TEXT_FINDER: &str = "https://media.githubusercontent.com/media/opencv/opencv_zoo/\
        48b10fa505aeb51fbd127fc60a5c660040e823b7/models/text_detection_ppocr/\
        text_detection_en_ppocrv3_2023may.onnx";
const TEXT_FINDER_SHA256: &str = "03f550c6b406fda8bf54bd8327815f6c7e2edd98cea02348c93d879254366587";
const TEXT_FINDER_BYTES: u64 = 2_423_490;
/// CRNN (Apache-2.0), from the same place, which reads the words found.
const TEXT_READER: &str = "https://media.githubusercontent.com/media/opencv/opencv_zoo/\
        48b10fa505aeb51fbd127fc60a5c660040e823b7/models/text_recognition_crnn/\
        text_recognition_CRNN_EN_2021sep.onnx";
const TEXT_READER_SHA256: &str = "a84b1f6e11a65c2d733cb0cc1f014aae3f99051e3f11447dc282faa678eee544";
const TEXT_READER_BYTES: u64 = 33_823_087;
/// How big the two downloads are, for telling the user before they start.
pub const TEXT_MEGABYTES: u64 = (TEXT_FINDER_BYTES + TEXT_READER_BYTES).div_ceil(1_000_000);

/// `OpenCLIP`'s `ViT-B-32` trained on LAION-400M (MIT), from its own GitHub
/// release, which compares photos with typed descriptions.
pub const CLIP_MODEL: &str = "https://github.com/mlfoundations/open_clip/releases/download/\
        v0.2-weights/vit_b_32-quickgelu-laion400m_e32-46683a32.pt";
const CLIP_MODEL_SHA256: &str = "46683a32721d5c68911153698992361285d20ca690bb4f317c11e45c03d798fa";
const CLIP_MODEL_BYTES: u64 = 605_159_845;
/// CLIP's vocabulary, from the same project at a release tag.
const CLIP_VOCABULARY: &str = "https://raw.githubusercontent.com/mlfoundations/open_clip/\
        v2.24.0/src/open_clip/bpe_simple_vocab_16e6.txt.gz";
const CLIP_VOCABULARY_SHA256: &str =
    "924691ac288e54409236115652ad4aa250f48203de50a9e4722a6ecd48d6804a";
const CLIP_VOCABULARY_BYTES: u64 = 1_356_917;
/// How big the two downloads are, for telling the user before they start.
pub const CLIP_MEGABYTES: u64 = (CLIP_MODEL_BYTES + CLIP_VOCABULARY_BYTES).div_ceil(1_000_000);

/// The published file and how to know it.
struct Published<'a> {
    url: &'a str,
    sha256: &'a str,
    bytes: u64,
    name: &'a str,
}

const SFACE: Published<'static> = Published {
    url: FACE_MODEL,
    sha256: FACE_MODEL_SHA256,
    bytes: FACE_MODEL_BYTES,
    name: "face_recognition_sface_2021dec.onnx",
};

const PPRESNET: Published<'static> = Published {
    url: THINGS_MODEL,
    sha256: THINGS_MODEL_SHA256,
    bytes: THINGS_MODEL_BYTES,
    name: "image_classification_ppresnet50_2022jan.onnx",
};

const CLIP: Published<'static> = Published {
    url: CLIP_MODEL,
    sha256: CLIP_MODEL_SHA256,
    bytes: CLIP_MODEL_BYTES,
    name: "vit_b_32-quickgelu-laion400m_e32-46683a32.pt",
};

const CLIP_WORDS: Published<'static> = Published {
    url: CLIP_VOCABULARY,
    sha256: CLIP_VOCABULARY_SHA256,
    bytes: CLIP_VOCABULARY_BYTES,
    name: "bpe_simple_vocab_16e6.txt.gz",
};

const PPOCR: Published<'static> = Published {
    url: TEXT_FINDER,
    sha256: TEXT_FINDER_SHA256,
    bytes: TEXT_FINDER_BYTES,
    name: "text_detection_en_ppocrv3_2023may.onnx",
};

const CRNN: Published<'static> = Published {
    url: TEXT_READER,
    sha256: TEXT_READER_SHA256,
    bytes: TEXT_READER_BYTES,
    name: "text_recognition_CRNN_EN_2021sep.onnx",
};

/// The text finding and reading models' files, downloading each first if
/// it is not here.
///
/// # Errors
///
/// Fails when a download fails or a file differs from the one published.
pub fn fetch_text_models(
    transport: &dyn Transport,
    cache: &Path,
) -> Result<(PathBuf, PathBuf), Failure> {
    Ok((PPOCR.fetch(transport, cache)?, CRNN.fetch(transport, cache)?))
}

/// Where the text models are kept, whether or not they are there yet.
#[must_use]
pub fn text_files(cache: &Path) -> (PathBuf, PathBuf) {
    (PPOCR.file(cache), CRNN.file(cache))
}

/// The description model's checkpoint and vocabulary files, downloading
/// each first if it is not here.
///
/// # Errors
///
/// Fails when a download fails or a file differs from the one published.
pub fn fetch_clip(transport: &dyn Transport, cache: &Path) -> Result<(PathBuf, PathBuf), Failure> {
    Ok((CLIP.fetch(transport, cache)?, CLIP_WORDS.fetch(transport, cache)?))
}

/// Where the description model and its vocabulary are kept, whether or
/// not they are there yet.
#[must_use]
pub fn clip_files(cache: &Path) -> (PathBuf, PathBuf) {
    (CLIP.file(cache), CLIP_WORDS.file(cache))
}

/// The description model's files if both were downloaded before.
#[must_use]
pub fn clip(cache: &Path) -> Option<(PathBuf, PathBuf)> {
    Some((CLIP.present(cache)?, CLIP_WORDS.present(cache)?))
}

/// The photo naming model's file, downloading it first if it is not here.
///
/// # Errors
///
/// Fails when the download fails or the file differs from the one published.
pub fn fetch_things_model(transport: &dyn Transport, cache: &Path) -> Result<PathBuf, Failure> {
    PPRESNET.fetch(transport, cache)
}

/// Where the model is kept, whether or not it is there yet.
#[must_use]
pub fn face_model_file(cache: &Path) -> PathBuf {
    SFACE.file(cache)
}

/// The model's file if it was downloaded before: present and the right
/// size. Its hash was checked when it came down.
#[must_use]
pub fn face_model(cache: &Path) -> Option<PathBuf> {
    SFACE.present(cache)
}

/// The model's file, downloading it first if it is not here.
///
/// # Errors
///
/// Fails when the download fails or the file differs from the one published.
pub fn fetch_face_model(transport: &dyn Transport, cache: &Path) -> Result<PathBuf, Failure> {
    SFACE.fetch(transport, cache)
}

impl Published<'_> {
    fn file(&self, cache: &Path) -> PathBuf {
        cache.join("models").join(self.name)
    }

    fn present(&self, cache: &Path) -> Option<PathBuf> {
        let file = self.file(cache);
        (fs::metadata(&file).ok()?.len() == self.bytes).then_some(file)
    }

    fn fetch(&self, transport: &dyn Transport, cache: &Path) -> Result<PathBuf, Failure> {
        if let Some(file) = self.present(cache) {
            return Ok(file);
        }
        let file = self.file(cache);
        let folder = file.parent().ok_or_else(|| Failure::Io("no folder for the model".into()))?;
        fs::create_dir_all(folder)?;
        let partial = file.with_extension("partial");
        let result = self.download(transport, &partial).and_then(|()| {
            fs::rename(&partial, &file)?;
            Ok(file)
        });
        if result.is_err() {
            drop(fs::remove_file(&partial));
        }
        result
    }

    fn download(&self, transport: &dyn Transport, partial: &Path) -> Result<(), Failure> {
        let mut sink = Hashing { file: File::create(partial)?, sha: Sha256::new() };
        let bytes = transport.stream(&Request::get(self.url), &mut sink)?;
        sink.file.sync_all()?;
        let sha = hex(&sink.sha.finalize());
        if bytes != self.bytes || sha != self.sha256 {
            return Err(Failure::Format(format!(
                "the downloaded model is not the published one ({bytes} bytes, sha256 {sha})"
            )));
        }
        Ok(())
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .try_fold(String::with_capacity(2 * bytes.len()), |mut hex, byte| {
            write!(hex, "{byte:02x}").map(|()| hex)
        })
        .unwrap_or_default()
}

/// Writes to the file and hashes what passes through.
struct Hashing {
    file: File,
    sha: Sha256,
}

impl Write for Hashing {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let written = self.file.write(bytes)?;
        self.sha.update(bytes.get(..written).unwrap_or_default());
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Script;

    const BODY: &str = "a tiny model";

    fn tiny(sha256: &str) -> Published<'_> {
        Published { url: "https://models.test/tiny.onnx", sha256, bytes: 12, name: "tiny.onnx" }
    }

    fn sha_of(text: &str) -> String {
        hex(&Sha256::digest(text.as_bytes()))
    }

    #[test]
    fn the_model_downloads_once_and_is_checked() {
        let cache = tempfile::tempdir().expect("temp");
        let script = Script::new(&[("tiny.onnx", BODY)]);
        let sha = sha_of(BODY);
        let model = tiny(&sha);
        assert!(model.present(cache.path()).is_none());
        let file = model.fetch(&script, cache.path()).expect("fetched");
        assert_eq!(fs::read_to_string(&file).expect("read"), BODY);
        assert_eq!(model.fetch(&script, cache.path()).expect("again"), file);
        assert_eq!(script.sent().len(), 1, "the second time it is already here");
    }

    #[test]
    fn a_wrong_or_failed_download_leaves_nothing_behind() {
        let cache = tempfile::tempdir().expect("temp");
        let wrong = Script::new(&[("tiny.onnx", "not the model")]);
        let sha = sha_of(BODY);
        assert!(matches!(tiny(&sha).fetch(&wrong, cache.path()), Err(Failure::Format(_))));
        let same_size = Script::new(&[("tiny.onnx", "a tiny MODEL")]);
        assert!(tiny(&sha).fetch(&same_size, cache.path()).is_err(), "the hash differs");
        let missing = Script::new(&[("tiny.onnx", "!404")]);
        assert!(tiny(&sha).fetch(&missing, cache.path()).is_err());
        let models = cache.path().join("models");
        assert_eq!(fs::read_dir(models).expect("folder").count(), 0);
        let blocked = cache.path().join("file");
        fs::write(&blocked, b"").expect("write");
        assert!(tiny(&sha).fetch(&Script::new(&[]), &blocked).is_err());
    }

    #[test]
    fn the_real_model_lives_in_the_cache() {
        let cache = Path::new("/cache");
        assert!(face_model_file(cache).ends_with("models/face_recognition_sface_2021dec.onnx"));
        assert!(face_model(cache).is_none());
        assert!(FACE_MODEL.contains("48b10fa5") && FACE_MODEL_MEGABYTES == 39);
        assert!(!FACE_MODEL.contains(' '), "the URL is one piece");
        let empty = tempfile::tempdir().expect("temp");
        assert!(fetch_face_model(&Script::new(&[]), empty.path()).is_err(), "offline here");
        assert!(THINGS_MODEL.contains("48b10fa5") && THINGS_MODEL_MEGABYTES == 103);
        assert!(!THINGS_MODEL.contains(' '));
        assert!(fetch_things_model(&Script::new(&[]), empty.path()).is_err());
        assert!(CLIP_MODEL.contains("v0.2-weights") && CLIP_MEGABYTES == 607);
        assert!(!CLIP_MODEL.contains(' ') && !CLIP_VOCABULARY.contains(' '));
        assert!(fetch_clip(&Script::new(&[]), empty.path()).is_err());
        assert!(clip(empty.path()).is_none());
        assert!(TEXT_FINDER.contains("48b10fa5") && TEXT_READER.contains("48b10fa5"));
        assert!(!TEXT_FINDER.contains(' ') && !TEXT_READER.contains(' ') && TEXT_MEGABYTES == 37);
        assert!(fetch_text_models(&Script::new(&[]), empty.path()).is_err());
        assert!(text_files(cache).1.ends_with("models/text_recognition_CRNN_EN_2021sep.onnx"));
    }
}
