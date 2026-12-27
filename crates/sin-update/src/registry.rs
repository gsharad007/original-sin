//! Writing to the registry of Windows, and taking it back.

use windows_registry::CURRENT_USER;

use crate::opening::{Entry, entries, folders, shared};

/// Offers the app for photos; what cannot be written leaves it out there.
pub(crate) fn offer() {
    let Ok(program) = std::env::current_exe() else { return };
    for Entry { key, name, text } in entries(&program.display().to_string()) {
        drop(CURRENT_USER.create(key).and_then(|place| place.set_string(name, text)));
    }
}

/// Takes back all that [`offer`] wrote, and nothing of other apps.
pub(crate) fn withdraw() {
    for folder in folders() {
        drop(CURRENT_USER.remove_tree(folder));
    }
    for (key, name) in shared() {
        let place = CURRENT_USER.options().read().write().open(key);
        drop(place.and_then(|place| place.remove_value(name)));
    }
}
