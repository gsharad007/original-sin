//! Writing to the registry of Windows, and taking it back.

use windows_registry::CURRENT_USER;

use crate::Installed;
use crate::opening::{Entry, Holder, command_key, entries, folders, holder, shared};

/// This program, and which copy of the app opens photos.
fn held() -> Option<(String, Holder)> {
    let program = std::env::current_exe().ok()?.display().to_string();
    let command = CURRENT_USER.open(command_key()).and_then(|key| key.get_string(""));
    let holder = holder(command.ok().as_deref(), &program);
    Some((program, holder))
}

/// Offers the app for photos, unless another copy of it is; what cannot be
/// written leaves it out there.
pub(crate) fn offer() {
    if let Some((program, Holder::Nobody | Holder::Own)) = held() {
        write(&program);
    }
}

/// Offers this copy, if Velopack installed it, once the copy that was is
/// gone.
pub fn offer_again() {
    if let (Some(_), Some((program, Holder::Nobody))) = (Installed::find(), held()) {
        write(&program);
    }
}

fn write(program: &str) {
    for Entry { key, name, text } in entries(program) {
        drop(CURRENT_USER.create(key).and_then(|place| place.set_string(name, text)));
    }
}

/// Takes back all that [`offer`] wrote, and nothing of other apps or of
/// another copy of this one.
pub(crate) fn withdraw() {
    if let Some((_, Holder::Nobody | Holder::Own)) = held() {
        remove();
    }
}

fn remove() {
    for folder in folders() {
        drop(CURRENT_USER.remove_tree(folder));
    }
    for (key, name) in shared() {
        let place = CURRENT_USER.options().read().write().open(key);
        drop(place.and_then(|place| place.remove_value(name)));
    }
}
