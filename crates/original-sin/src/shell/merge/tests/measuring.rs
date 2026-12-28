//! How sharp a file in doubt and the photo beside it are.

use super::*;

/// A picture of lines this many pixels wide, sharper the thinner they are.
fn lines(width: u32) -> Vec<u8> {
    let image = RgbImage::from_fn(256, 256, |x, _| {
        Rgb([if (x / width).is_multiple_of(2) { 0 } else { 255 }; 3])
    });
    let mut bytes = std::io::Cursor::new(Vec::new());
    image.write_to(&mut bytes, ImageFormat::Png).expect("encode");
    bytes.into_inner()
}

#[test]
fn how_sharp_each_of_two_versions_is_is_told_in_their_order() {
    let rig = rig();
    std::fs::write(rig.takeout.path().join("a.png"), lines(4)).expect("write");
    for (folder, other) in [
        (&rig.takeout, Beside::Takeout("b.png".into())),
        (&rig.library, Beside::Library("b.png".into())),
    ] {
        std::fs::write(folder.path().join("b.png"), lines(256)).expect("write");
        let measure = Cmd::Measure { request: rig.request(), path: "a.png".into(), other };
        run(measure, rig.post.clone(), &mut Cancel::default());
        let told = rig.messages().next().expect("told");
        let Msg::Measured(path, [sharp, plain]) = told else { panic!("measured") };
        assert_eq!((path.as_path(), plain), (Path::new("a.png"), 0));
        assert!(sharp > 1, "{sharp}");
    }
}

#[test]
fn nothing_is_told_of_one_that_cannot_be_opened() {
    let rig = rig();
    rig.photo("a.png", 1);
    let gone = Beside::Library("gone.png".into());
    assert_eq!(measured(&rig.request(), Path::new("a.png"), &gone), None);
}
