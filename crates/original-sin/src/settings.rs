use std::path::PathBuf;

use sin_core::Layout;
use sin_engine::Thoroughness;

use crate::app::App;
use crate::model::{Model, Screen, Setup};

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
        depth,
        problem: None,
    }
}

pub(crate) fn pairs(setup: &Setup) -> Vec<(&'static str, String)> {
    let paths = [("library", &setup.library), ("takeout", &setup.takeout)]
        .into_iter()
        .filter_map(|(key, path)| Some((key, path.as_ref()?.to_string_lossy().into_owned())));
    let depth = if setup.depth == Thoroughness::Deep { "deep" } else { "quick" };
    paths
        .chain([("layout", layout_key(setup.layout).to_owned()), ("depth", depth.to_owned())])
        .collect()
}

const CLIENT_ID: &str = "drive-client-id";
const CLIENT_SECRET: &str = "drive-client-secret";
const TILE_SERVER: &str = "tile-server";
const THUMB_SIZE: &str = "thumb-size";
const THUMB_LIMIT: &str = "thumb-limit";
const CHECK_UPDATES: &str = "check-updates";

/// The whole app as it was left: the import setup, the Drive client, the
/// map server and the thumbnail size.
pub(crate) fn restore_app(get: impl Fn(&str) -> Option<String>) -> App {
    let mut app = App::new(Model::new(Screen::Setup(restore(&get))));
    app.drive.client.id = get(CLIENT_ID).unwrap_or_default();
    app.drive.client.secret = get(CLIENT_SECRET).unwrap_or_default();
    app.map.server = get(TILE_SERVER).unwrap_or_default();
    if let Some(size) = get(THUMB_SIZE).and_then(|size| size.parse().ok()) {
        app.library.thumb_size = size;
    }
    if let Some(limit) = get(THUMB_LIMIT).and_then(|limit| limit.parse().ok()) {
        app.library.thumb_limit = limit;
    }
    app.updates.check = get(CHECK_UPDATES).as_deref() != Some("off");
    app
}

pub(crate) fn app_pairs(app: &App) -> Vec<(&'static str, String)> {
    let mut pairs = pairs(&app.merge.setup_snapshot());
    pairs.extend([
        (CLIENT_ID, app.drive.client.id.clone()),
        (CLIENT_SECRET, app.drive.client.secret.clone()),
        (TILE_SERVER, app.map.server.clone()),
        (THUMB_SIZE, app.library.thumb_size.to_string()),
        (THUMB_LIMIT, app.library.thumb_limit.to_string()),
        (CHECK_UPDATES, if app.updates.check { "on" } else { "off" }.to_owned()),
    ]);
    pairs
}

const fn layout_key(layout: Layout) -> &'static str {
    match layout {
        Layout::YearDay => "year-day",
        Layout::YearMonth => "year-month",
        Layout::Year => "year",
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    #[test]
    fn settings_survive_a_round_trip() {
        let setup = Setup {
            library: Some("/photos".into()),
            takeout: Some("/takeout".into()),
            layout: Layout::YearMonth,
            depth: Thoroughness::Deep,
            problem: None,
        };
        let stored: BTreeMap<_, _> = pairs(&setup).into_iter().collect();
        assert_eq!(restore(|key| stored.get(key).cloned()), setup);
    }

    #[test]
    fn the_app_settings_survive_a_round_trip() {
        let mut app = restore_app(|_| None);
        app.drive.client.id = "id".into();
        app.map.server = "https://t/{z}/{x}/{y}.png".into();
        app.library.thumb_size = 200.0;
        app.library.thumb_limit = 5 << 30;
        app.updates.check = false;
        let stored: BTreeMap<_, _> = app_pairs(&app).into_iter().collect();
        let back = restore_app(|key| stored.get(key).cloned());
        assert_eq!(back.drive.client.id, "id");
        assert_eq!(back.map.server, app.map.server);
        assert!((back.library.thumb_size - 200.0).abs() < f32::EPSILON);
        assert_eq!(back.library.thumb_limit, 5 << 30);
        assert!(!back.updates.check && restore_app(|_| None).updates.check);
    }

    #[test]
    fn empty_storage_gives_the_default_setup() {
        assert_eq!(restore(|_| None), Setup::new());
    }
}
