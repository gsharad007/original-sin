//! What is shown of a file in doubt and of the one beside it.

use super::*;

const AVIF: &[u8] = include_bytes!("../../../../../sin-avif/tests/fixtures/clean.avif");

fn previewed(rig: &Rig, path: &str) -> Option<Arc<[u8]>> {
    let command = Cmd::LoadPreview { request: rig.request(), path: path.into() };
    run(command, rig.post.clone(), &mut Cancel::default());
    let told = rig.messages().next().expect("told");
    let Msg::PreviewReady(of, bytes) = told else { panic!("previewed") };
    assert_eq!(of, Path::new(path));
    bytes
}

#[test]
fn previews_return_the_bytes_or_nothing() {
    let rig = rig();
    rig.photo("a.png", 10);
    assert!(previewed(&rig, "a.png").is_some_and(|bytes| !bytes.is_empty()));
    assert!(previewed(&rig, "gone.png").is_none());
    std::fs::write(rig.takeout.path().join("broken.heic"), b"not one").expect("write");
    assert!(previewed(&rig, "broken.heic").is_none());
}

#[test]
fn photos_the_window_cannot_draw_are_shown_from_either_side() {
    let rig = rig();
    std::fs::write(rig.takeout.path().join("a.avif"), AVIF).expect("write");
    let mine = rig.library.path().join("mine.avif");
    std::fs::write(&mine, AVIF).expect("write");
    for path in ["a.avif", mine.to_str().expect("text")] {
        let shown = previewed(&rig, path).expect("shown");
        assert_eq!(image::guess_format(&shown).expect("known"), ImageFormat::Jpeg);
    }
}
