use std::sync::Mutex;

use image::{Rgba, RgbaImage};
use sin_catalog::{Develop, Original, Rotation};
use sin_core::ContentHash;

use super::frames::{self, Layer};
use super::*;
use crate::play::probe;

/// A frame small enough for tests to draw quickly.
const TINY: Size = Size { name: "Tiny", width: 64, height: 48 };

fn nothing(_: usize) {}

fn solid(colour: [u8; 3], (width, height): (u32, u32)) -> RgbaImage {
    let [red, green, blue] = colour;
    RgbaImage::from_pixel(width, height, Rgba([red, green, blue, 255]))
}

/// Photos of solid colours in `root`, with an unreadable one wherever a
/// colour is missing.
fn library(root: &Path, colours: &[Option<[u8; 3]>]) -> Vec<SheetItem> {
    let named = colours.iter().zip(1_u8..);
    named
        .map(|(colour, n)| {
            let relative = PathBuf::from(format!("{n}.png"));
            let path = root.join(&relative);
            match colour {
                Some(colour) => solid(*colour, (80, 60)).save(&path).expect("save"),
                None => fs::write(&path, b"not a picture").expect("write"),
            }
            let (content, rotation) = (ContentHash::from_bytes([n; 32]), Rotation::default());
            SheetItem { relative, content, rotation, develop: Develop::default() }
        })
        .collect()
}

/// A folder of photos in `colours`, as `library` makes them, when this
/// machine has ffmpeg to make a slideshow of them.
fn with_ffmpeg(colours: &[Option<[u8; 3]>]) -> Option<(tempfile::TempDir, Vec<SheetItem>)> {
    ffmpeg()?;
    let folder = tempfile::tempdir().expect("folder");
    let items = library(folder.path(), colours);
    Some((folder, items))
}

fn tiny(seconds: u32) -> SlideshowOptions {
    SlideshowOptions { size: TINY, seconds, fade: true, zoom: false, music: None }
}

/// The picture `at` seconds into the video.
fn picture_at(video: &Path, at: f64) -> RgbaImage {
    let program = &ffmpeg().expect("ffmpeg");
    let out = Command::new(program)
        .args(["-nostdin", "-v", "error", "-ss", &format!("{at}"), "-i"])
        .arg(video)
        .args(["-frames:v", "1", "-f", "image2pipe", "-vcodec", "png", "-"])
        .output()
        .expect("ran");
    image::load_from_memory(&out.stdout).expect("a picture").into_rgba8()
}

/// How loud the sound is for half a second from `at`.
fn loudness(video: &Path, at: f64) -> f64 {
    let program = &ffmpeg().expect("ffmpeg");
    let out = Command::new(program)
        .args(["-nostdin", "-v", "error", "-ss", &format!("{at}"), "-t", "0.5", "-i"])
        .arg(video)
        .args(["-map", "0:a:0", "-f", "s16le", "-ac", "1", "-ar", "8000", "-"])
        .output()
        .expect("ran");
    let samples: Vec<f64> =
        out.stdout.as_chunks::<2>().0.iter().map(|&b| f64::from(i16::from_le_bytes(b))).collect();
    (samples.iter().map(|s| s * s).sum::<f64>() / whole(samples.len().max(1))).sqrt()
}

fn near(colour: Rgba<u8>, expected: [u8; 3]) -> bool {
    colour.0[..3].iter().zip(expected).all(|(&got, want)| got.abs_diff(want) < 40)
}

#[test]
fn photos_fade_across_the_cut_with_shares_that_add_up() {
    let timing = Timing::new(4, true);
    assert_eq!(timing, Timing { seconds: 4.0, fade: 1.0 });
    let start = layers(timing, 0.0, (true, true));
    let entering = [Layer { offset: 0, progress: 0.1, weight: 0.5 }];
    let leaving = Layer { offset: -1, progress: 0.9, weight: 0.5 };
    assert_eq!(start, [entering[0], leaving]);
    let end = layers(timing, 3.9, (true, true));
    assert_eq!(end.iter().map(|layer| layer.offset).collect::<Vec<_>>(), [0, 1]);
    assert!((end[1].weight - 0.4).abs() < 1e-9 && (end[1].progress - 0.08).abs() < 1e-9);
    for tenth in 0..40 {
        let shown = layers(timing, f64::from(tenth) / 10.0, (true, true));
        assert!((shown.iter().map(|layer| layer.weight).sum::<f64>() - 1.0).abs() < 1e-9);
    }
    assert_eq!(layers(timing, 0.0, (false, true)).len(), 1);
    assert_eq!(layers(timing, 2.0, (true, true)).len(), 1);
    let cut = Timing::new(3, false);
    assert_eq!(layers(cut, 1.5, (true, true)), [Layer { offset: 0, progress: 0.5, weight: 1.0 }]);
    assert_eq!(Timing::new(1, true).fade, 0.5);
}

#[test]
fn the_first_photo_comes_out_of_black_and_the_last_goes_back() {
    let timing = Timing::new(4, true);
    let light = |at, ends| brightness(timing, at, ends);
    assert_eq!([light(0.0, (true, false)), light(0.25, (true, false))], [0.0, 0.5]);
    assert_eq!([light(1.0, (true, false)), light(3.99, (true, false))], [1.0, 1.0]);
    assert_eq!([light(3.5, (false, true)), light(2.0, (false, false))], [0.5, 1.0]);
}

#[test]
fn a_card_holds_the_whole_photo_over_a_dim_copy_of_it() {
    let square = solid([200, 100, 0], (40, 40));
    let still = frames::card(&square, (64, 48), None);
    assert_eq!((still.width, still.height), (64, 48));
    let at = |x: usize, y: usize| &still.pixels[3 * (y * 64 + x)..][..3];
    assert_eq!(at(32, 24), [200, 100, 0]);
    assert!(
        at(2, 24).iter().zip([80, 40, 0]).all(|(&got, want): (&u8, u8)| got.abs_diff(want) < 6)
    );
    let zooming = frames::card(&square, (64, 48), Some(true));
    assert_eq!((zooming.width, zooming.height), (70, 53));
    assert_eq!(card_size((1920, 1080), true), (2112, 1188));
}

#[test]
fn a_photo_lies_in_the_middle_of_its_card() {
    let shown = |size| {
        let card = frames::card(&solid([200, 100, 0], size), (64, 48), None);
        move |x: usize, y: usize| card.pixels[3 * (y * 64 + x)] > 150
    };
    let (tall, wide) = (shown((20, 40)), shown((40, 10)));
    assert_eq!([19, 20, 43, 44].map(|x| tall(x, 24)), [false, true, true, false]);
    assert_eq!([15, 16, 31, 32].map(|y| wide(32, y)), [false, true, true, false]);
}

#[test]
fn zooms_go_between_the_whole_card_and_its_middle() {
    let ramp = RgbaImage::from_fn(64, 48, |x, _| Rgba([byte_of(x * 255 / 63), 0, 0, 255]));
    let reds = |zoom_in, progress| {
        let card = frames::card(&ramp, (64, 48), Some(zoom_in));
        let frame = frames::frame(&[(&card, progress, 1.0)], (64, 48), 1.0);
        (frame[3 * 64 * 24], frame[3 * 64 * 25 - 3])
    };
    let (whole_in, middle_in) = (reds(true, 0.0), reds(true, 1.0));
    assert!(whole_in.0 < 5 && whole_in.1 > 250, "all of it: {whole_in:?}");
    assert!(middle_in.0 > 6 && middle_in.1 < 249, "its middle: {middle_in:?}");
    assert_eq!(reds(false, 0.0), middle_in);
    assert_eq!(reds(false, 1.0), whole_in);
}

#[test]
fn frames_mix_the_photos_fading_into_each_other() {
    let [red, blue] =
        [[255, 0, 0], [0, 0, 255]].map(|c| frames::card(&solid(c, (64, 48)), (64, 48), None));
    let mixed = frames::frame(&[(&red, 0.5, 0.75), (&blue, 0.5, 0.25)], (64, 48), 1.0);
    assert_eq!(mixed[..3], [191, 0, 64]);
    let dark = frames::frame(&[(&red, 0.5, 1.0)], (64, 48), 0.5);
    assert_eq!(dark[..3], [128, 0, 0]);
    assert_eq!(dark.len(), 64 * 48 * 3);
}

/// How the video says it was made.
pub(super) fn said_by(video: &Path) -> Making {
    sin_catalog::xmp::making_in(&fs::read(video).expect("read")).expect("how it was made")
}

#[test]
fn a_slideshow_shows_each_photo_in_turn_and_passes_over_unreadable_ones() {
    let folder = tempfile::tempdir().expect("folder");
    let Some(program) = ffmpeg() else { return };
    let colours = [Some([230, 20, 20]), None, Some([20, 200, 20]), Some([20, 20, 230])];
    let items = library(folder.path(), &colours);
    let heard = Mutex::new(Vec::new());
    let report = |done: usize| heard.lock().expect("lock").push(done);
    let options = tiny(3);
    let made = make(folder.path(), &items, &options, &Cancel::default(), &report).expect("made");
    assert_eq!(made, folder.path().join("Slideshows/Slideshow.mp4"));
    let clip = probe(&made).expect("a video");
    assert!((8.9..9.2).contains(&clip.duration), "three photos of three seconds: {clip:?}");
    assert_eq!((clip.width, clip.height, clip.rate, clip.sound), (64, 48, 30.0, false));
    for (at, colour) in [(1.5, [230, 20, 20]), (4.5, [20, 200, 20]), (7.5, [20, 20, 230])] {
        let picture = picture_at(&made, at);
        assert!(near(*picture.get_pixel(32, 24), colour), "{at}: {:?}", picture.get_pixel(32, 24));
    }
    assert_eq!(*heard.lock().expect("lock"), [1, 3, 4]);
    let shown = [&items[0], &items[2], &items[3]];
    assert_eq!(said_by(&made), options.making(&shown), "without the one passed over");
    let again =
        make_with(&program, (folder.path(), &items), &options, (&Cancel::default(), &nothing));
    assert_eq!(again, Ok(folder.path().join("Slideshows/Slideshow (2).mp4")));
}

#[test]
fn music_plays_again_under_the_photos_and_fades_out_at_the_end() {
    let folder = tempfile::tempdir().expect("folder");
    let music = folder.path().join("tune.wav");
    let hum = ["-f", "lavfi", "-i", "sine=frequency=440:duration=2"];
    if !sin_fixtures::filmed(&hum, &music).expect("filmed") {
        return;
    }
    let items = library(folder.path(), &[Some([200, 0, 0]), Some([0, 0, 200])]);
    let heard = Mutex::new(Vec::new());
    let report = |done: usize| heard.lock().expect("lock").push(done);
    let tune = sin_engine::hash_of(&fs::read(&music).expect("read"));
    let options = SlideshowOptions { music: Some(music), zoom: true, ..tiny(3) };
    let made = make(folder.path(), &items, &options, &Cancel::default(), &report).expect("made");
    let clip = probe(&made).expect("a video");
    assert!(clip.sound && (5.9..6.2).contains(&clip.duration), "{clip:?}");
    let (looped, ending) = (loudness(&made, 4.0), loudness(&made, 5.5));
    assert!(looped > 1000.0 && ending < looped / 2.0, "{looped} then {ending}");
    assert_eq!(*heard.lock().expect("lock"), [1, 2, 3]);
    let said = said_by(&made);
    let (photos, last) = parts(&said);
    let last = last.map(|last| (last.name.as_str(), last.content));
    assert_eq!((photos.len(), last), (2, Some(("tune.wav", tune))));
    let left: Vec<_> = fs::read_dir(made.parent().expect("folder")).expect("list").collect();
    assert_eq!(left.len(), 1, "no file without sound is left");
}

#[test]
fn a_zooming_slideshow_that_passes_a_photo_over_is_made_as_the_rest_alone() {
    let colours = [None, Some([200, 0, 0]), Some([0, 200, 0])];
    let Some((folder, items)) = with_ffmpeg(&colours) else { return };
    let ramp = RgbaImage::from_fn(80, 60, |x, y| Rgba([byte_of(x * 3), byte_of(y * 4), 0, 255]));
    ramp.save(folder.path().join(&items[1].relative)).expect("one that shows how it zooms");
    let options = SlideshowOptions { zoom: true, ..tiny(1) };
    let of = |items| {
        let made = make(folder.path(), items, &options, &Cancel::default(), &nothing);
        fs::read(made.expect("made")).expect("read")
    };
    assert!(of(&items) == of(&items[1..]), "to the byte");
    let left = fs::read_dir(folder.path().join(FOLDER)).expect("list").count();
    assert_eq!(left, 2, "the one that passed it over is gone");
}

#[test]
fn a_video_without_music_was_made_from_photos_alone() {
    let content = ContentHash::from_bytes([1; 32]);
    let photos = ["a.jpg", "b.jpg"].map(|name| Original::whole(Path::new(name), content));
    let making = Making::new("slideshow", photos.to_vec());
    assert_eq!(parts(&making), (&photos[..], None));
}

#[test]
fn every_choice_reads_back_but_for_the_music() {
    for (size, seconds) in Size::ALL.into_iter().zip(SECONDS) {
        let options =
            SlideshowOptions { size, seconds, fade: seconds > 3, zoom: seconds < 6, music: None };
        assert_eq!(SlideshowOptions::from_making(&options.making(&[])), Some(options));
    }
    assert_eq!(SlideshowOptions::from_making(&tiny(3).making(&[])), None, "no size offered");
    let endless = SlideshowOptions { seconds: 4_000_000_000, ..SlideshowOptions::default() };
    assert_eq!(SlideshowOptions::from_making(&endless.making(&[])), None);
}

#[test]
fn a_stopped_slideshow_or_one_of_unreadable_photos_leaves_nothing_behind() {
    let colours = [Some([200, 0, 0]), Some([0, 200, 0]), Some([0, 0, 200])];
    let Some((folder, items)) = with_ffmpeg(&colours) else { return };
    let root = folder.path();
    let cancel = Cancel::default();
    let stop = |done: usize| {
        if done == 1 {
            cancel.request();
        }
    };
    let stopped = make(root, &items, &tiny(3), &cancel, &stop);
    assert_eq!(stopped, Err("Stopped making the slideshow.".to_owned()));
    let none = make(root, &library(root, &[None, None]), &tiny(3), &Cancel::default(), &nothing);
    assert_eq!(none, Err("None of the photos could be read.".to_owned()));
    assert_eq!(fs::read_dir(root.join(FOLDER)).expect("list").count(), 0);
}

#[test]
fn music_without_sound_is_turned_away_before_any_work() {
    let Some((folder, items)) = with_ffmpeg(&[Some([200, 0, 0]), Some([0, 200, 0])]) else {
        return;
    };
    let root = folder.path();
    let silent = root.join("song.mp3");
    fs::write(&silent, b"no sound here").expect("write");
    let options = SlideshowOptions { music: Some(silent), ..tiny(3) };
    let unheard = make(root, &items, &options, &Cancel::default(), &nothing);
    assert_eq!(unheard, Err("song.mp3 has no sound that can be played.".to_owned()));
    assert!(!root.join(FOLDER).exists());
}

#[test]
fn the_choices_are_sizes_every_player_takes() {
    assert!(Size::ALL.iter().all(|size| size.width % 2 == 0 && size.height % 2 == 0));
    assert_eq!(SlideshowOptions::default().size.pixels(), (1920, 1080));
    assert!(SECONDS.contains(&SlideshowOptions::default().seconds));
}

fn byte_of(value: u32) -> u8 {
    u8::try_from(value).unwrap_or(u8::MAX)
}
