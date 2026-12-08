use std::path::PathBuf;

use sin_core::Layout;
use sin_engine::Thoroughness;

use crate::model::Setup;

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
    fn empty_storage_gives_the_default_setup() {
        assert_eq!(restore(|_| None), Setup::new());
    }
}
