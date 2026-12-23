//! What keys do while something is in hand: a slider held by its key, a
//! tool, a video, or photos being sorted.

use sin_catalog::develop::Adjust;

use super::{Command, Does, Slide, does, here, say};
use crate::app::Msg;
use crate::app::library::retouch::{Brush, Msg as Retouch};
use crate::app::library::sorting::{Choice, Msg as Sort};

const fn slide(id: &'static str, keys: super::Keys, slide: Slide) -> Command {
    does((id, slide.name), keys, Does::Slide(slide))
}

pub(super) const SLIDES: [Command; 6] = [
    slide(
        "slide.exposure",
        &["J"],
        Slide { name: "Exposure", value: |recipe| recipe.exposure, make: Adjust::Exposure },
    ),
    slide(
        "slide.contrast",
        &["K"],
        Slide { name: "Contrast", value: |recipe| recipe.contrast, make: Adjust::Contrast },
    ),
    slide(
        "slide.shadows",
        &["S"],
        Slide { name: "Shadows", value: |recipe| recipe.shadows, make: Adjust::Shadows },
    ),
    slide(
        "slide.highlights",
        &["H"],
        Slide { name: "Highlights", value: |recipe| recipe.highlights, make: Adjust::Highlights },
    ),
    slide(
        "slide.saturation",
        &["Y"],
        Slide { name: "Saturation", value: |recipe| recipe.saturation, make: Adjust::Saturation },
    ),
    slide(
        "slide.warmth",
        &["M"],
        Slide { name: "Warmth", value: |recipe| recipe.warmth, make: Adjust::Warmth },
    ),
];

pub(super) const HAND: [Command; 3] = [
    does(
        ("hand.crop", "Apply the crop"),
        &["Enter"],
        Does::Several(|library| {
            let cropping = library.retouch.brush == Some(Brush::Crop);
            cropping.then(|| Retouch::ApplyCrop.into()).into_iter().collect()
        }),
    ),
    does(
        ("hand.down", "Put the tool down"),
        &["Esc"],
        Does::Several(|library| {
            let held = library.retouch.brush.is_some();
            held.then(|| Retouch::Brush(None).into()).into_iter().collect()
        }),
    ),
    here(("hand.original", "Hold to see the original"), &["O"]),
];

fn sort(choice: Choice) -> Msg {
    Sort::Choose(choice).into()
}

pub(super) const SORTING: [Command; 5] = [
    say(("sort.keep", "Keep"), &["Right", "P"], |_| sort(Choice::Keep)),
    say(("sort.bin", "Bin"), &["Left", "X", "Del"], |_| sort(Choice::Bin)),
    say(("sort.favourite", "Favourite"), &["Up", "F"], |_| sort(Choice::Favourite)),
    say(("sort.back", "Go back one"), &["Down", "Backspace", "Ctrl+Z"], |_| Sort::Back.into()),
    say(("sort.stop", "Stop sorting"), &["Esc"], |_| Sort::Stop.into()),
];

pub(super) const VIDEO: [Command; 4] = [
    here(("video.play", "Play or pause"), &["Space"]),
    here(("video.start", "Start the part to keep here"), &["I"]).line("Start, end of what to keep"),
    here(("video.end", "End the part to keep here"), &["O"]).line("Start, end of what to keep"),
    here(("video.mute", "Sound off or on"), &["M"]),
];
