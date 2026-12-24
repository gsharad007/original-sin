use eframe::egui::{self};

use crate::app::Msg;
use crate::app::library::colours::Colours;
use crate::app::library::{Library, THUMB_LIMITS, backup, colours, folders, load};
use crate::text;

/// The library's folders: its own and those added from elsewhere, each of
/// which can be taken out again, and the way to add one.
pub(super) fn library_folders(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    let mut picked = Vec::new();
    if let Some(root) = &library.root {
        ui.label(crate::view::library::muted(format!("{} (the library's own)", root.display())));
    }
    for (folder, there) in &library.folders {
        picked.extend(added_folder(folder, *there, ui));
    }
    let add = ui.button("Add a folder\u{2026}").on_hover_text(
        "Shows the photos in another folder, such as one on a second disk, with the \
            rest. They stay where they are, and the library keeps the folder in its list.",
    );
    picked.extend(add.clicked().then(|| folders::Msg::Add.into()));
    ui.label(crate::view::library::muted(
        "New photos in any of these are picked up as they arrive.",
    ));
    ui.separator();
    picked.extend(large_copies(library, ui));
    picked
}

const LARGE: &str = "While a disk is not plugged in, its photos can still be found, looked at \
    and marked, and what you change is written once it is back. With this they show at screen \
    size rather than as enlarged thumbnails.";

/// Whether screen-size copies of the photos in added folders are kept, and
/// what they take.
fn large_copies(library: &Library, ui: &mut egui::Ui) -> Option<Msg> {
    let usage = library.large.usage;
    let (count, held) = (text::count(usage.files), text::human_bytes(usage.bytes));
    let mut on = library.large.on;
    let switched = ui.checkbox(&mut on, "Keep screen-size copies of photos in added folders");
    let switched = switched.on_hover_text(LARGE);
    ui.label(crate::view::library::muted(format!("{count} copies, {held} on this computer")));
    switched.changed().then(|| load::Msg::KeepLarge(on).into())
}

/// A folder added to the library, and the way to take it out again.
fn added_folder(folder: &std::path::Path, there: bool, ui: &mut egui::Ui) -> Option<Msg> {
    let name = folder.display();
    let label = if there { name.to_string() } else { format!("{name} (away)") };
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
pub(super) fn backup(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
    const HOW: &str = "Copies what is new or changed, reads every copy back to check it, \
                        and never deletes anything from the backup.";
    let Some(place) = library.backup_place() else {
        let first = ui.button("Back up to a folder\u{2026}").on_hover_text(HOW);
        return first.clicked().then(|| backup::Msg::Choose.into()).into_iter().collect();
    };
    ui.label(crate::view::library::muted(format!("To {}", place.folder.display())));
    ui.label(crate::view::library::muted(place.last.as_ref().map_or_else(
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
pub(super) fn cache(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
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
pub(super) fn screen_colours(library: &Library, ui: &mut egui::Ui) -> Vec<Msg> {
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
pub(super) fn size(bytes: u64) -> String {
    if bytes >= 1 << 30 { format!("{} GB", bytes >> 30) } else { format!("{} MB", bytes >> 20) }
}
