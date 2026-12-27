//! Making, sharing and finding: what the menus offer.

use sin_cloud::models;

use super::Hint::{self, Fetches, Says};
use super::{Command, say};
use crate::app::library::{
    Tool, collage, describe, faces, family, judging, load, merge, picks, print, prints, remake,
    slideshow, stitch, studying, things, tools, writing,
};
use crate::app::{Msg, home, restore};

fn run(tool: Tool) -> Msg {
    tools::Msg::Run(tool).into()
}

/// Making something new of the chosen photos.
pub(crate) const MAKING: [Command; 7] = [
    say(("make.collage", "Make a collage\u{2026}"), &[], |_| collage::Msg::Open.into()),
    say(("make.video", "Make a slideshow video\u{2026}"), &[], |_| slideshow::Msg::Open.into()),
    say(("make.sheet", "Contact sheet\u{2026}"), &[], |_| run(Tool::ContactSheet)),
    say(("make.panorama", "Stitch a panorama"), &[], |_| stitch::Msg::Start.into()),
    say(("make.hdr", "Merge exposures (HDR)"), &[], |_| merge::Msg::Start.into()),
    say(("make.split", "Split scanned prints"), &[], |_| prints::Msg::Start.into()).hint(SPLIT),
    say(("make.again", "Make again\u{2026}"), &[], |_| remake::Msg::Open.into()).hint(AGAIN),
];

const SPLIT: Hint = Says(
    "Finds each print laid on the scanner in the chosen scans, straightens it and saves it beside \
        the scan as a photo of its own. Leave a gap around each print.",
);

const AGAIN: Hint = Says(
    "Makes a copy, collage, panorama or video made here once more, from its unchanged originals and \
        the settings it carries, as a new file. It tells what it will make and asks first.",
);

/// Giving the chosen photos to others.
pub(crate) const SHARING: [Command; 6] = [
    say(("share.export", "Export copies\u{2026}"), &["Ctrl+E"], |_| run(Tool::Export)),
    say(("share.print", "Print\u{2026}"), &["Ctrl+P"], |_| print::Msg::Open.into()),
    say(("share.gallery", "Make a web gallery\u{2026}"), &[], |_| run(Tool::Gallery)).hint(GALLERY),
    say(("share.picks", "Take in picks\u{2026}"), &[], |_| picks::Msg::Ask.into()).hint(PICKS),
    say(("share.upload", "Upload to Google Drive\u{2026}"), &[], |_| run(Tool::Upload))
        .hint(UPLOAD),
    say(("share.update", "Update shared albums"), &[], |_| family::Msg::Update.into()).hint(SHARED),
];

const GALLERY: Hint = Says(
    "A page of the photos with their captions, in a new folder, to open in any browser, copy to a \
        stick or put on a website. It needs no internet, and those who look can pick photos and \
        send you their picks.",
);
const PICKS: Hint = Says(
    "Whoever looks at a web gallery can pick photos, remark on them and send you that as text. \
        This puts their picks in an album and their remarks in the photos' notes.",
);
const UPLOAD: Hint = Says(
    "Copies made as the export settings say, in a new folder in your Google Drive. Set up Google \
        Drive under Import first.",
);
const SHARED: Hint = Says(
    "Sends the shared albums' new and changed photos to their Drive folders, takes out those no \
        longer in them, and brings in what family added. Right-click an album to share it.",
);

/// Looking at photos so they can be found by what is in them.
pub(crate) const FINDING: [Command; 7] = [
    say(("find.everything", "Find everything in photos"), &[], |_| {
        studying::Msg::Everything.into()
    })
    .hint(EVERYTHING),
    say(("find.flaws", "Find blurry photos, shut eyes and bursts"), &[], |_| {
        judging::Msg::Judge.into()
    })
    .hint(FLAWS),
    say(("find.copies", "Find copies and look-alikes"), &[], |_| run(Tool::LookAlikes)),
    say(("find.things", "Find what photos show"), &[], |_| things::Msg::Find.into()).hint(THINGS),
    say(("find.faces", "Find and group faces"), &[], |_| faces::Msg::Find.into()).hint(FACES),
    say(("find.words", "Read text in photos"), &[], |_| writing::Msg::Read.into()).hint(WORDS),
    say(("find.learn", "Learn to search by description"), &[], |_| describe::Msg::Learn.into())
        .hint(LEARN),
];

const EVERYTHING: Hint = Fetches(
    "Does all of these, one after another, while you carry on.",
    models::THINGS_MODEL_MEGABYTES
        + models::FACE_MODEL_MEGABYTES
        + models::TEXT_MEGABYTES
        + models::CLIP_MEGABYTES,
);
const FLAWS: Hint = Says(
    "Looks at every photo for blur and for eyes shut, and finds photos taken in quick runs, so \
        you can choose which to keep under Blurry, Eyes shut and Bursts. Nothing is downloaded \
        and your photos never leave this computer.",
);
const THINGS: Hint = Fetches(
    "Names what every photo shows (dog, beach, church, pizza\u{2026}), so you can search for it \
        and browse it under Things.",
    models::THINGS_MODEL_MEGABYTES,
);
const FACES: Hint = Fetches(
    "Finds faces in every photo and gathers look-alikes under Unnamed faces.",
    models::FACE_MODEL_MEGABYTES,
);
const WORDS: Hint = Fetches(
    "Reads the words written in every photo (signs, shirts, menus, whiteboards), so you can find \
        a photo by them with text:word in the search box.",
    models::TEXT_MEGABYTES,
);
const LEARN: Hint = Fetches(
    "Looks at every photo once, so you can find photos by describing them (kids on a beach at \
        sunset) with Describe beside the search box.",
    models::CLIP_MEGABYTES,
);

/// Placing photos and naming their places.
pub(crate) const PLACING: [Command; 2] = [
    say(("find.geotag", "Geotag from a track or location history\u{2026}"), &[], |_| {
        run(Tool::Geotag)
    }),
    say(("find.places", "Name places (GeoNames)"), &[], |_| run(Tool::NamePlaces)),
];

/// Keeping the library itself.
pub(crate) const KEEPING: [Command; 5] = [
    say(("library.home", "Phones at home\u{2026}"), &[], |_| home::Msg::Ask.into()).hint(HOME),
    say(("library.restore", "Restore from a backup\u{2026}"), &[], |_| restore::Msg::Open.into())
        .hint(RESTORE),
    say(("library.reload", "Reload library"), &[], |_| load::Msg::Reload.into()),
    say(("library.rehash", "Read every file again"), &[], |_| load::Msg::Rehash.into())
        .hint(REHASH),
    say(("library.picasa", "Import Picasa stars, tags and albums"), &[], |_| run(Tool::Picasa)),
];

const HOME: Hint = Says(
    "Lets the phones and computers on your home network look through the library in their browsers, \
        and send you photos. It is off until you turn it on, and needs a code.",
);
const REHASH: Hint = Says(
    "Reads every photo and video whole, as if for the first time, and says which hold something \
        else than before. Changes are found by themselves: this is for files that changed without \
        their size or time showing it.",
);
const RESTORE: Hint = Says(
    "Compares a backup with the library and brings back what is missing or damaged, or the whole \
        library into an empty folder. It asks before copying anything.",
);
