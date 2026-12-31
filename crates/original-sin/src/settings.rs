use std::path::PathBuf;

use sin_catalog::Likeness;
use sin_catalog::develop::Preset;
use sin_core::Layout;
use sin_engine::Thoroughness;

use crate::app::App;
use crate::app::keymap::Keymap;
use crate::app::library::colours::Colours;
use crate::app::library::pace::Pace;
use crate::app::library::rights::CopyDetails;
use crate::app::library::{Library, Looks};
use crate::model::{Model, Screen, Setup};

mod backups;
mod home;
mod templates;

pub(crate) fn restore(get: impl Fn(&str) -> Option<String>) -> Setup {
    let layout =
        get("layout").and_then(|key| Layout::ALL.into_iter().find(|l| layout_key(*l) == key));
    let depth = match get("depth").as_deref() {
        Some("deep") => Thoroughness::Deep,
        _ => Thoroughness::Quick,
    };
    Setup {
        library: get("library").map(PathBuf::from),
        takeout: get("takeout").map(PathBuf::from),
        layout: layout.unwrap_or_default(),
        by_hand: get(LAYOUT_BY_HAND).as_deref() == Some("yes"),
        depth,
        ..Setup::default()
    }
}

pub(crate) fn pairs(setup: &Setup) -> Vec<(&'static str, String)> {
    let paths = [("library", &setup.library), ("takeout", &setup.takeout)]
        .into_iter()
        .filter_map(|(key, path)| Some((key, path.as_ref()?.to_string_lossy().into_owned())));
    let depth = if setup.depth == Thoroughness::Deep { "deep" } else { "quick" };
    let by_hand = if setup.by_hand { "yes" } else { "no" };
    let layout = layout_key(setup.layout);
    let chosen = [("layout", layout), ("depth", depth), (LAYOUT_BY_HAND, by_hand)];
    paths.chain(chosen.map(|(key, value)| (key, value.to_owned()))).collect()
}

const LAYOUT_BY_HAND: &str = "layout-by-hand";
const CLIENT_ID: &str = "drive-client-id";
const CLIENT_SECRET: &str = "drive-client-secret";
const TILE_SERVER: &str = "tile-server";
const THUMB_SIZE: &str = "thumb-size";
const THUMB_LIMIT: &str = "thumb-limit";
const CHECK_UPDATES: &str = "check-updates";
const BACKUPS: &str = "backups";
const DESCRIBE: &str = "describe";
const SCREEN: &str = "screen";
const COPY_DETAILS: &str = "copy-details";
const TEMPLATES: &str = "rights-templates";
const CODES: &str = "short-codes";
const PAIRS: &str = "stack-pairs";
const LOOKS: &str = "looks";
const PACE: &str = "speed-or-quality";
const KEYS: &str = "keys";
const LIKENESS: &str = "likeness";
const BACK_UP_IMPORTS: &str = "back-up-imports";
const LARGE_COPIES: &str = "large-copies";
const PRESETS: &str = "edit-presets";

/// The whole app as it was left: the import setup, the Drive client, the
/// map server and the thumbnail size.
pub(crate) fn restore_app(get: impl Fn(&str) -> Option<String>) -> App {
    let mut app = App::new(Model::new(Screen::Setup(restore(&get))));
    app.drive.client.id = get(CLIENT_ID).unwrap_or_default();
    app.drive.client.secret = get(CLIENT_SECRET).unwrap_or_default();
    app.map.server = get(TILE_SERVER).unwrap_or_default();
    app.updates.check = get(CHECK_UPDATES).as_deref() != Some("off");
    app.keymap = get(KEYS).map(|text| Keymap::from_text(&text)).unwrap_or_default();
    restore_library(&mut app.library, &get);
    App { home: home::read(&get), ..app }
}

fn restore_library(library: &mut Library, get: impl Fn(&str) -> Option<String>) {
    restore_places(library, &get);
    if let Some(size) = get(THUMB_SIZE).and_then(|size| size.parse().ok()) {
        library.thumb_size = size;
    }
    if let Some(limit) = get(THUMB_LIMIT).and_then(|limit| limit.parse().ok()) {
        library.thumb_limit = limit;
    }
    library.alikes.likeness = get(LIKENESS).map(|key| Likeness::from_key(&key)).unwrap_or_default();
    library.looks = get(LOOKS).map(|text| Looks::from_text(&text)).unwrap_or_default();
    library.pace = get(PACE).map(|text| Pace::from_text(&text)).unwrap_or_default();
    library.screen = get(SCREEN).map(|text| colours(&text)).unwrap_or_default();
    library.copy_details =
        get(COPY_DETAILS).map(|key| CopyDetails::from_key(&key)).unwrap_or_default();
    library.templates = get(TEMPLATES).map(|text| templates::read(&text)).unwrap_or_default();
    library.codes.kept = get(CODES).unwrap_or_default();
    library.retouch.presets = get(PRESETS)
        .map(|text| text.lines().filter_map(Preset::from_line).collect())
        .unwrap_or_default();
}

/// Where the library is backed up, and what is switched on or off.
fn restore_places(library: &mut Library, get: impl Fn(&str) -> Option<String>) {
    let on = |key: &str| get(key).as_deref() == Some("on");
    library.backups = get(BACKUPS).map(|text| backups::read(&text)).unwrap_or_default();
    library.backups.after_import = on(BACK_UP_IMPORTS);
    library.large.on = on(LARGE_COPIES);
    library.by_description = on(DESCRIBE);
    library.separate_pairs = get(PAIRS).as_deref() == Some("off");
}

/// The edit presets, one a line.
fn presets_text(presets: &[Preset]) -> String {
    presets.iter().map(|preset| preset.to_line() + "\n").collect()
}

/// The screen's colours from their setting: `standard`, `wide`, or the
/// profile file's path.
fn colours(text: &str) -> Colours {
    match text {
        "standard" | "" => Colours::Standard,
        "wide" => Colours::Wide,
        file => Colours::Profile(PathBuf::from(file)),
    }
}

fn colours_text(colours: &Colours) -> String {
    match colours {
        Colours::Standard => "standard".to_owned(),
        Colours::Wide => "wide".to_owned(),
        Colours::Profile(file) => file.to_string_lossy().into_owned(),
    }
}

pub(crate) fn app_pairs(app: &App) -> Vec<(&'static str, String)> {
    let mut pairs = pairs(&app.merge.setup_snapshot());
    pairs.extend([
        (CLIENT_ID, app.drive.client.id.clone()),
        (CLIENT_SECRET, app.drive.client.secret.clone()),
        (TILE_SERVER, app.map.server.clone()),
        (KEYS, app.keymap.to_text()),
    ]);
    pairs.extend(library_pairs(&app.library));
    pairs.extend(home::pairs(&app.home));
    pairs.extend(switches(app).map(|(name, on)| (name, if on { "on" } else { "off" }.to_owned())));
    pairs
}

fn library_pairs(library: &Library) -> [(&'static str, String); 11] {
    [
        (THUMB_SIZE, library.thumb_size.to_string()),
        (THUMB_LIMIT, library.thumb_limit.to_string()),
        (BACKUPS, backups::text(&library.backups)),
        (SCREEN, colours_text(&library.screen)),
        (LIKENESS, library.alikes.likeness.key().to_owned()),
        (COPY_DETAILS, library.copy_details.key().to_owned()),
        (TEMPLATES, templates::text(&library.templates)),
        (CODES, library.codes.kept.clone()),
        (LOOKS, library.looks.to_text()),
        (PACE, library.pace.to_text()),
        (PRESETS, presets_text(&library.retouch.presets)),
    ]
}

const fn switches(app: &App) -> [(&'static str, bool); 5] {
    [
        (BACK_UP_IMPORTS, app.library.backups.after_import),
        (LARGE_COPIES, app.library.large.on),
        (CHECK_UPDATES, app.updates.check),
        (DESCRIBE, app.library.by_description),
        (PAIRS, !app.library.separate_pairs),
    ]
}

const fn layout_key(layout: Layout) -> &'static str {
    match layout {
        Layout::YearDay => "year-day",
        Layout::YearMonth => "year-month",
        Layout::Year => "year",
        Layout::Day => "day",
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::app::library::backup::Place;

    #[test]
    fn a_layout_followed_again_is_no_longer_by_hand() {
        let mut storage = std::collections::BTreeMap::new();
        for by_hand in [true, false] {
            storage.extend(pairs(&Setup { by_hand, ..Setup::new() }));
            let get = |key: &str| storage.get(key).cloned();
            assert_eq!(restore(get).by_hand, by_hand);
        }
    }

    #[test]
    fn settings_survive_a_round_trip() {
        let setup = Setup {
            library: Some("/photos".into()),
            takeout: Some("/takeout".into()),
            layout: Layout::YearMonth,
            by_hand: true,
            depth: Thoroughness::Deep,
            ..Setup::new()
        };
        let stored: BTreeMap<_, _> = pairs(&setup).into_iter().collect();
        assert_eq!(restore(|key| stored.get(key).cloned()), setup);
        for layout in Layout::ALL {
            let stored: BTreeMap<_, _> =
                pairs(&Setup { layout, ..Setup::default() }).into_iter().collect();
            assert_eq!(restore(|key| stored.get(key).cloned()).layout, layout);
        }
    }

    #[test]
    fn the_app_settings_survive_a_round_trip() {
        let mut app = restore_app(|_| None);
        app.drive.client.id = "id".into();
        app.map.server = "https://t/{z}/{x}/{y}.png".into();
        app.library.thumb_size = 200.0;
        app.library.thumb_limit = 5 << 30;
        app.library.large.on = true;
        app.library.alikes.likeness = Likeness::Loose;
        app.updates.check = false;
        app.library.by_description = true;
        let place = Place { folder: "/backup".into(), last: Some("2026-12-09".into()) };
        app.library.backups.add("/photos".into(), place.clone());
        app.library.backups.add("/photos".into(), Place { folder: "/more".into(), last: None });
        app.library.backups.add("/other".into(), Place { last: None, ..place });
        app.library.backups.after_import = true;
        let stored: BTreeMap<_, _> = app_pairs(&app).into_iter().collect();
        let back = restore_app(|key| stored.get(key).cloned());
        assert_eq!(back.drive.client.id, "id");
        assert_eq!(back.map.server, app.map.server);
        assert!((back.library.thumb_size - 200.0).abs() < f32::EPSILON);
        assert_eq!(back.library.thumb_limit, 5 << 30);
        assert!(back.library.large.on);
        assert_eq!(back.library.alikes.likeness, Likeness::Loose);
        assert!(!back.updates.check && restore_app(|_| None).updates.check);
        assert!(back.library.by_description && !restore_app(|_| None).library.by_description);
        assert_eq!(back.library.backups, app.library.backups);
        assert_eq!(backups::read("broken line\n").each().count(), 0);
    }

    #[test]
    fn showing_stacks_apart_survives_a_round_trip() {
        let mut app = restore_app(|_| None);
        assert!(!app.library.separate_pairs, "stacked unless asked");
        app.library.separate_pairs = true;
        let stored: BTreeMap<_, _> = app_pairs(&app).into_iter().collect();
        let back = restore_app(|key| stored.get(key).cloned()).library;
        assert!(back.separate_pairs);
    }

    #[test]
    fn the_screens_colours_survive_a_round_trip() {
        let mut app = restore_app(|_| None);
        assert_eq!(app.library.screen, Colours::Standard);
        for screen in [Colours::Standard, Colours::Wide, Colours::Profile("/my.icc".into())] {
            app.library.screen = screen.clone();
            let stored: BTreeMap<_, _> = app_pairs(&app).into_iter().collect();
            assert_eq!(restore_app(|key| stored.get(key).cloned()).library.screen, screen);
        }
    }

    #[test]
    fn copy_details_and_short_codes_survive_a_round_trip() {
        let mut app = restore_app(|_| None);
        assert_eq!(app.library.copy_details, CopyDetails::WithoutPlace);
        app.library.copy_details = CopyDetails::WithPlace;
        app.library.codes.kept = "ak Ada King\nbo Bo".into();
        let stored: BTreeMap<_, _> = app_pairs(&app).into_iter().collect();
        let back = restore_app(|key| stored.get(key).cloned()).library;
        assert_eq!(back.copy_details, CopyDetails::WithPlace);
        assert_eq!(back.codes, app.library.codes);
        assert_eq!(CopyDetails::from_key("odd"), CopyDetails::WithoutPlace);
    }

    #[test]
    fn edit_presets_are_kept_between_runs() {
        let mut app = restore_app(|_| None);
        let look = sin_catalog::Develop { exposure: 25, ..sin_catalog::Develop::default() };
        let presets = vec![
            Preset { name: "Bright".into(), look },
            Preset { name: "Plain".into(), look: sin_catalog::Develop::default() },
        ];
        app.library.retouch.presets.clone_from(&presets);
        let stored: std::collections::HashMap<_, _> = app_pairs(&app).into_iter().collect();
        let back = restore_app(|key| stored.get(key).cloned()).library;
        assert_eq!(back.retouch.presets, presets);
        let odd = restore_app(|key| (key == PRESETS).then(|| "\tExposure=3\nKept\n".to_owned()));
        assert_eq!(odd.library.retouch.presets.len(), 1, "a line with no name is passed over");
    }

    #[test]
    fn empty_storage_gives_the_default_setup() {
        assert_eq!(restore(|_| None), Setup::new());
    }
}
