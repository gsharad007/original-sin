//! The photo context menu and the Tools menu.

use eframe::egui::{self, Button};
use sin_catalog::develop::{Adjust, Develop, Finish};
use sin_catalog::{Edit, Flag, Rating, Rotation};
use sin_library::export::Format;
use sin_library::watermark::Corner;

use super::{field, retouch};
use crate::app::Msg;
use crate::app::library::colours::Colours;
use crate::app::library::retouch::Msg as Retouch;
use crate::app::library::rights::{self, CopyDetails};
use crate::app::library::{
    Field, Library, THUMB_LIMITS, Tool, backup, collage, colours, describe, edit, faces, family,
    folders, judging, load, merge, organise, print, prints, slideshow, stitch, things, tools,
    writeback, writing,
};
use crate::text;

fn item(ui: &mut egui::Ui, label: &str, msg: impl Into<Msg>) -> Option<Msg> {
    ui.button(label).clicked().then(|| msg.into())
}

fn apply(ui: &mut egui::Ui, label: &str, change: Edit) -> Option<Msg> {
    item(ui, label, edit::Msg::Apply(change))
}

/// What a right-click on a photo offers.
pub(super) fn photo(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let favorite =
        library.current().and_then(|at| library.catalog.get(at)).is_some_and(|e| e.meta.favorite);
    let mut picked = vec![
        apply(
            ui,
            if favorite { "Unfavourite (F)" } else { "Favourite (F)" },
            Edit::Favorite(!favorite),
        ),
        apply(ui, "Pick (P)", Edit::Flag(Flag::Picked)),
        apply(ui, "Reject (X)", Edit::Flag(Flag::Rejected)),
        apply(ui, "Unflag (U)", Edit::Flag(Flag::Unflagged)),
        apply(ui, "Turn right (R)", Edit::Rotate(Rotation::quarter_turns(1))),
        apply(ui, "Turn left (L)", Edit::Rotate(Rotation::quarter_turns(3))),
    ];
    picked.extend(more(library, ui));
    picked.extend(files(ui));
    picked.into_iter().flatten().collect()
}

/// The rating and edit submenus, and taking a face out of the group on
/// show.
fn more(library: &Library, ui: &mut egui::Ui) -> Vec<Option<Msg>> {
    let mut picked = Vec::new();
    ui.menu_button("Rating", |ui| picked.extend(ratings(ui)));
    ui.menu_button("Edits", |ui| picked.extend(edits(library, ui)));
    if library.faces.chosen.is_some() {
        picked.push(super::faces::not_them(library, ui));
    }
    ui.separator();
    picked
}

/// Opening, showing, moving, renaming and binning the file.
fn files(ui: &mut egui::Ui) -> [Option<Msg>; 5] {
    let open = item(ui, "Open in default app", tools::Msg::Run(Tool::OpenFile));
    let show = item(ui, "Show in folder", tools::Msg::Run(Tool::ShowInFolder));
    ui.separator();
    [
        open,
        show,
        item(ui, "Move to folder\u{2026}", organise::Msg::Move),
        item(ui, "Rename\u{2026} (F2)", organise::Msg::Rename),
        item(ui, "Move to trash\u{2026} (Del)", organise::Msg::Trash),
    ]
}

/// Picasa's one-click fixes for every chosen photo, and moving edits from
/// one photo to others.
fn edits(library: &Library, ui: &mut egui::Ui) -> Vec<Option<Msg>> {
    let mut picked = Vec::new();
    if let Some(at) = library.current().filter(|_| ui.button("Edit in viewer (E)").clicked()) {
        picked.extend(retouch::open_editor(at).map(Some));
    }
    picked.extend([
        fix(ui, "\u{2728} I'm feeling lucky", Adjust::Lucky),
        fix(ui, "Auto contrast", Adjust::AutoContrast(true)),
        fix(ui, "Auto colour", Adjust::AutoColour(true)),
        fix(ui, "Black & white", Adjust::Finish(Finish::BlackWhite)),
        fix(ui, "Sepia", Adjust::Finish(Finish::Sepia)),
        fix(ui, "Sharpen", Adjust::Sharpen(40)),
    ]);
    ui.separator();
    picked.extend(moving(library, ui));
    picked.extend(presets(library, ui));
    picked.extend(copies(library, ui));
    picked
}

/// Another set of edits for the chosen photos' files, or taking virtual
/// copies away.
fn copies(library: &Library, ui: &mut egui::Ui) -> Vec<Option<Msg>> {
    ui.separator();
    let mut picked = vec![item(ui, "Make virtual copy (Ctrl+')", organise::Msg::VirtualCopy)];
    if library.only_copies() {
        picked.push(item(ui, "Remove virtual copy\u{2026}", organise::Msg::Trash));
    }
    picked
}

/// Each preset, to give to every chosen photo.
fn presets(library: &Library, ui: &mut egui::Ui) -> Vec<Option<Msg>> {
    let kept = &library.retouch.presets;
    let menu = ui.add_enabled_ui(!kept.is_empty(), |ui| {
        ui.menu_button("Apply preset", |ui| {
            let given = kept
                .iter()
                .enumerate()
                .map(|(at, preset)| item(ui, &preset.name, Retouch::ApplyPreset(at)));
            given.collect::<Vec<_>>()
        })
    });
    menu.inner.inner.unwrap_or_default()
}

fn fix(ui: &mut egui::Ui, label: &str, change: Adjust) -> Option<Msg> {
    item(ui, label, Retouch::Adjust(change))
}

/// Copying edits from one photo, pasting them on others, or dropping them.
fn moving(library: &Library, ui: &mut egui::Ui) -> [Option<Msg>; 3] {
    let copy = item(ui, "Copy edits", Retouch::Copy);
    let paste = ui.add_enabled(library.retouch.copied.is_some(), Button::new("Paste edits"));
    let paste = paste.clicked().then(|| Retouch::Paste.into());
    [copy, paste, fix(ui, "Reset edits", Adjust::All(Develop::default()))]
}

fn ratings(ui: &mut egui::Ui) -> Vec<Option<Msg>> {
    (0..=Rating::MAX)
        .map(|stars| {
            let label = if stars == 0 {
                "No stars (0)".to_owned()
            } else {
                format!("{} ({stars})", "\u{2605}".repeat(usize::from(stars)))
            };
            Rating::new(stars).and_then(|rating| apply(ui, &label, Edit::Rate(rating)))
        })
        .collect()
}

/// The batch tools, with their few settings.
pub(super) fn tools(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let made = making(ui);
    let growing = super::growing::menu(library, ui);
    let picked = vec![
        item(ui, "Geotag from a track or location history\u{2026}", tools::Msg::Run(Tool::Geotag)),
        item(ui, "Find copies and look-alikes", tools::Msg::Run(Tool::LookAlikes)),
        item(ui, "Name places (GeoNames)", tools::Msg::Run(Tool::NamePlaces)),
        find_faces(ui),
        find_things(ui),
        read_writing(ui),
        find_flaws(ui),
        learn_descriptions(ui),
        item(ui, "Import Picasa stars, tags and albums", tools::Msg::Run(Tool::Picasa)),
        item(ui, "Reload library", load::Msg::Reload),
    ];
    ui.separator();
    let picked = made.into_iter().chain(picked).flatten().chain(growing);
    picked.chain(submenus(library, ui)).collect()
}

/// The tools that make something of the photos: copies, pages, pictures,
/// videos and galleries.
fn making(ui: &mut egui::Ui) -> [Option<Msg>; 11] {
    [
        item(ui, "Export copies\u{2026}", tools::Msg::Run(Tool::Export)),
        item(ui, "Print\u{2026} (Ctrl+P)", print::Msg::Open),
        item(ui, "Make a collage\u{2026}", collage::Msg::Open),
        item(ui, "Merge exposures (HDR)", merge::Msg::Start),
        item(ui, "Stitch a panorama", stitch::Msg::Start),
        split_prints(ui),
        item(ui, "Make a slideshow video\u{2026}", slideshow::Msg::Open),
        item(ui, "Contact sheet\u{2026}", tools::Msg::Run(Tool::ContactSheet)),
        web_gallery(ui),
        upload(ui),
        update_shared(ui),
    ]
}

/// Splitting the chosen scans into their prints.
fn split_prints(ui: &mut egui::Ui) -> Option<Msg> {
    let hover = "Finds each print laid on the scanner in the chosen scans, straightens it \
                    and saves it beside the scan as a photo of its own. Leave a gap around \
                    each print.";
    let button = ui.button("Split scanned prints").on_hover_text(hover);
    button.clicked().then(|| prints::Msg::Start.into())
}

/// The tools' settings, and backing up, each in a menu of its own.
fn submenus(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    type Menu = fn(&Library, &mut egui::Ui) -> Vec<Msg>;
    let menus: [(&str, Menu); 8] = [
        ("Folders", library_folders),
        ("Export settings", export_settings),
        ("Sharing settings", sharing_settings),
        ("Fix dates", dates),
        ("Details in files", in_files),
        ("Thumbnail cache", cache),
        ("Screen colours", screen_colours),
        ("Backup", backup),
    ];
    let mut picked = Vec::new();
    for (name, show) in menus {
        ui.menu_button(name, |ui| picked.extend(show(library, ui)));
    }
    picked
}

/// Writing what is said about photos into the photos themselves.
fn in_files(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut on = library.write_back.in_photos();
    let hover = "Also writes stars, labels, tags, captions, people, places, dates, creator \
                    and copyright into JPEG, PNG, WebP, TIFF, HEIC and AVIF photos, where other \
                    programs see them. The picture itself is never changed, and sidecars are \
                    still written. Raw files and videos keep their details in sidecars only.";
    let toggle = ui.checkbox(&mut on, "Write details into the photos too");
    let mut picked: Vec<Msg> = toggle
        .on_hover_text(hover)
        .changed()
        .then(|| writeback::Msg::Switch(on).into())
        .into_iter()
        .collect();
    let now = ui.button("Write into the chosen photos now").on_hover_text(
        "Writes what the chosen photos say into them once, whether or not the setting is on.",
    );
    picked.extend(now.clicked().then(|| writeback::Msg::Chosen.into()));
    picked
}

/// The library's folders: its own and those added from elsewhere, each of
/// which can be taken out again, and the way to add one.
fn library_folders(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = Vec::new();
    if let Some(root) = &library.root {
        ui.label(super::muted(format!("{} (the library's own)", root.display())));
    }
    for (folder, there) in &library.folders {
        picked.extend(added_folder(folder, *there, ui));
    }
    let add = ui.button("Add a folder\u{2026}").on_hover_text(
        "Shows the photos in another folder, such as one on a second disk, with the \
            rest. They stay where they are, and the library keeps the folder in its list.",
    );
    picked.extend(add.clicked().then(|| folders::Msg::Add.into()));
    ui.label(super::muted("New photos in any of these are picked up as they arrive."));
    picked
}

/// A folder added to the library, and the way to take it out again.
fn added_folder(folder: &std::path::Path, there: bool, ui: &mut egui::Ui) -> Option<Msg> {
    let name = folder.display();
    let label = if there { name.to_string() } else { format!("{name} (not there)") };
    let mut picked = None;
    ui.menu_button(label, |ui| {
        let out = ui
            .button("Take out of the library")
            .on_hover_text("Its photos are no longer shown. Their files stay where they are.");
        picked = out.clicked().then(|| folders::Msg::Remove(folder.to_path_buf()).into());
    });
    picked
}

/// Backing up: where to, when last, and the ways to run it.
fn backup(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    const HOW: &str = "Copies what is new or changed, reads every copy back to check it, \
                        and never deletes anything from the backup.";
    let Some(place) = library.backup_place() else {
        let first = ui.button("Back up to a folder\u{2026}").on_hover_text(HOW);
        return first.clicked().then(|| backup::Msg::Choose.into()).into_iter().collect();
    };
    ui.label(super::muted(format!("To {}", place.folder.display())));
    ui.label(super::muted(place.last.as_ref().map_or_else(
        || "Not backed up in full yet".to_owned(),
        |day| format!("Last backed up in full {day}"),
    )));
    backup_again(HOW, ui)
}

/// Backing up again, checking every copy, or to another folder.
fn backup_again(how: &str, ui: &mut egui::Ui) -> Vec<Msg> {
    let now = ui.button("Back up now").on_hover_text(how);
    let deep = ui.button("Check every copy, then back up").on_hover_text(
        "Also reads every copy already in the backup and compares it with the library, \
            to find copies that went bad. Slower.",
    );
    let elsewhere = ui.button("Back up to another folder\u{2026}");
    [(now, backup::Msg::Run { deep: false }), (deep, backup::Msg::Run { deep: true })]
        .into_iter()
        .chain([(elsewhere, backup::Msg::Choose)])
        .filter_map(|(button, msg)| button.clicked().then(|| msg.into()))
        .collect()
}

/// How much the thumbnail cache holds, and the most it may.
fn cache(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    if let Some(usage) = library.thumb_usage {
        let held = text::human_bytes(usage.bytes);
        ui.label(format!("Holds {held} in {} thumbnails", text::count(usage.files)));
    }
    THUMB_LIMITS
        .into_iter()
        .filter_map(|limit| {
            let chosen = ui.radio(library.thumb_limit == limit, format!("At most {}", size(limit)));
            chosen.clicked().then(|| load::Msg::CacheLimit(limit).into())
        })
        .collect()
}

/// What the screen shows, for photos to be turned into: most show sRGB,
/// wide ones Display P3, and a calibrated one what its profile says.
fn screen_colours(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let screen = &library.screen;
    let choices = [
        (Colours::Standard, "Standard (sRGB)", "What most screens show."),
        (Colours::Wide, "Wide (Display P3)", "Many laptops and newer monitors show this."),
    ];
    let mut picked: Vec<Msg> = choices
        .into_iter()
        .filter_map(|(colours, label, hover)| {
            let chosen = ui.radio(*screen == colours, label).on_hover_text(hover);
            chosen.clicked().then(|| colours::Msg::Choose(colours).into())
        })
        .collect();
    picked.extend(screen_profile(screen, ui));
    picked
}

/// The screen's own profile: the one chosen, or the way to choose one.
fn screen_profile(screen: &Colours, ui: &mut egui::Ui) -> Option<Msg> {
    let label = match screen {
        Colours::Profile(file) => {
            let name = file.file_name().unwrap_or(file.as_os_str());
            format!("Profile: {}", name.to_string_lossy())
        }
        _ => "The screen's own profile\u{2026}".to_owned(),
    };
    let hover = "An ICC profile from the screen's maker or a calibration. Windows keeps them in \
                    C:\\Windows\\System32\\spool\\drivers\\color, Linux in ~/.local/share/icc.";
    let own = ui.radio(matches!(screen, Colours::Profile(_)), label).on_hover_text(hover);
    own.clicked().then(|| colours::Msg::PickProfile.into())
}

/// A limit in whole megabytes or gigabytes.
fn size(bytes: u64) -> String {
    if bytes >= 1 << 30 { format!("{} GB", bytes >> 30) } else { format!("{} MB", bytes >> 20) }
}

/// Naming what photos show, with what it fetches the first time.
fn find_things(ui: &mut egui::Ui) -> Option<Msg> {
    let hover = format!(
        "Looks at every photo and names what it shows (dog, beach, church, pizza\u{2026}), \
            so you can search for it and browse it under Things. The first time, it \
            downloads a {} MB model from GitHub. Your photos never leave this computer.",
        sin_cloud::models::THINGS_MODEL_MEGABYTES
    );
    let button = ui.button("Find what photos show").on_hover_text(hover);
    button.clicked().then(|| things::Msg::Find.into())
}

/// Reading the text in photos, with what it fetches the first time.
fn read_writing(ui: &mut egui::Ui) -> Option<Msg> {
    let hover = format!(
        "Reads the words written in every photo (signs, shirts, menus, \
            whiteboards), so you can find a photo by them with text:word in the \
            search box. The first time, it downloads {} MB of models from GitHub. \
            Your photos never leave this computer.",
        sin_cloud::models::TEXT_MEGABYTES
    );
    let button = ui.button("Read text in photos").on_hover_text(hover);
    button.clicked().then(|| writing::Msg::Read.into())
}

/// Judging photos for blur and shut eyes, with nothing to fetch.
fn find_flaws(ui: &mut egui::Ui) -> Option<Msg> {
    let hover = "Looks at every photo for blur and for eyes shut, and finds photos \
                    taken in quick runs, so you can choose which to keep under Blurry, \
                    Eyes shut and Bursts. Nothing is downloaded and your photos never \
                    leave this computer.";
    let button = ui.button("Find blurry photos, shut eyes and bursts").on_hover_text(hover);
    button.clicked().then(|| judging::Msg::Judge.into())
}

/// Looking at photos so they can be found by description.
fn learn_descriptions(ui: &mut egui::Ui) -> Option<Msg> {
    let hover = format!(
        "Looks at every photo once, so you can find photos by describing them \
            (kids on a beach at sunset) with Describe beside the search box. The first \
            time, it downloads a {} MB model from GitHub. Your photos never leave this \
            computer.",
        sin_cloud::models::CLIP_MEGABYTES
    );
    let button = ui.button("Learn to search by description").on_hover_text(hover);
    button.clicked().then(|| describe::Msg::Learn.into())
}

/// Finding faces, with what it fetches the first time.
fn find_faces(ui: &mut egui::Ui) -> Option<Msg> {
    let hover = format!(
        "Finds faces in every photo and gathers look-alikes under Unnamed faces. \
            The first time, it downloads a {} MB face model from GitHub. \
            Your photos never leave this computer.",
        sin_cloud::models::FACE_MODEL_MEGABYTES
    );
    let button = ui.button("Find and group faces").on_hover_text(hover);
    button.clicked().then(|| faces::Msg::Find.into())
}

/// Picasa's "Adjust date and time": shift or set the chosen photos' times.
/// The corrected time goes in the sidecar; the file keeps its own.
fn dates(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.label("Move the times by, e.g. +2h or -1d 30m");
    let mut picked = field(library, ui, Field::Shift, "+1h");
    picked.extend(item(ui, "Shift chosen photos", edit::Msg::Commit(Field::Shift)));
    ui.separator();
    ui.label("Or set them to");
    picked.extend(field(library, ui, Field::Taken, "2024-03-01 10:00"));
    picked.extend(item(ui, "Set chosen photos", edit::Msg::Commit(Field::Taken)));
    ui.separator();
    picked.extend(apply(ui, "Back to the camera's times", Edit::Taken(None)));
    picked
}

fn export_settings(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let formats = [
        ("JPEG", Format::Jpeg { quality: 90 }),
        ("AVIF (smaller files, slow to make)", Format::Avif { quality: 80 }),
        ("PNG", Format::Png),
        ("WebP (lossless)", Format::WebP),
        ("TIFF (lossless)", Format::Tiff),
        ("Original file (no edits)", Format::Original),
    ];
    let mut picked: Vec<Msg> = formats
        .into_iter()
        .filter(|(label, format)| ui.radio(library.format == *format, *label).clicked())
        .map(|(_, format)| tools::Msg::Format(format).into())
        .collect();
    ui.label("Longest side in pixels (empty keeps the size)");
    picked.extend(field(library, ui, Field::Side, "2048"));
    ui.label("File names: {name} {date} {time} {seq} {camera} {rating}");
    picked.extend(field(library, ui, Field::Template, "{date}-{seq}"));
    picked.extend(watermark(library, ui));
    picked.extend(copy_details(library, ui));
    picked
}

/// What copies say about the photo.
fn copy_details(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let hint = "The creator, copyright, caption, tags, stars and date go in each JPEG, PNG, \
                WebP, TIFF and AVIF copy, where other apps and websites read them. An \
                original file is copied as it is.";
    ui.label("What copies say about the photo").on_hover_text(hint);
    CopyDetails::ALL
        .into_iter()
        .filter(|&details| ui.radio(library.copy_details == details, details.label()).clicked())
        .map(|details| rights::Msg::CopyDetails(details).into())
        .collect()
}

/// A web gallery of the chosen photos, or of all shown.
fn web_gallery(ui: &mut egui::Ui) -> Option<Msg> {
    let hint = "A page of the photos with their captions, in a new folder, to open in any \
                browser, copy to a stick or put on a website. It needs no internet.";
    let made = ui.button("Make a web gallery\u{2026}").on_hover_text(hint).clicked();
    made.then(|| tools::Msg::Run(Tool::Gallery).into())
}

/// Copies of the chosen photos, or of all shown, in a new Drive folder.
fn upload(ui: &mut egui::Ui) -> Option<Msg> {
    let hint = "Copies made as the export settings say, in a new folder in your Google \
                Drive. Set up Google Drive under Import first.";
    let sent = ui.button("Upload to Google Drive\u{2026}").on_hover_text(hint).clicked();
    sent.then(|| tools::Msg::Run(Tool::Upload).into())
}

/// Albums shared with family, brought up to date both ways.
fn update_shared(ui: &mut egui::Ui) -> Option<Msg> {
    let hint = "Sends the shared albums' new and changed photos to their Drive folders, takes \
                out those no longer in them, and brings in what family added. Right-click \
                an album to share it.";
    let update = ui.button("Update shared albums").on_hover_text(hint).clicked();
    update.then(|| family::Msg::Update.into())
}

/// The title of galleries and Drive folders; the rest follows the export
/// settings.
fn sharing_settings(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.label("Title of web galleries and Drive folders (empty names it after what is shown)");
    let picked = field(library, ui, Field::ShareTitle, &library.share_title());
    ui.label(super::muted(
        "Galleries take their size and watermark from the export settings; uploads also \
            take the format and file names.",
    ));
    picked
}

/// A line of text stamped on every copy, in the corner chosen.
fn watermark(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    ui.label("Watermark (empty for none)");
    let mut picked = field(library, ui, Field::Watermark, "\u{a9} Your Name");
    ui.horizontal_wrapped(|ui| {
        for corner in Corner::ALL {
            if ui.radio(library.corner == corner, corner.name()).clicked() {
                picked.push(tools::Msg::Corner(corner).into());
            }
        }
    });
    picked
}
