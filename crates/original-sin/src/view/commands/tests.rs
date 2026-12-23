//! What must hold of all commands and both sets of keys.

use std::collections::BTreeSet;

use super::*;
use crate::app::App;
use crate::app::keymap::{Scheme, clash};

fn keymap(scheme: Scheme) -> Keymap {
    Keymap::from_text(scheme.name())
}

#[test]
fn every_command_has_an_id_and_a_name_of_its_own() {
    let ids: BTreeSet<_> = all().map(|(_, command)| command.id).collect();
    assert_eq!(ids.len(), all().count());
    let offered = || all().filter(|(place, _)| place.is_offered());
    let names: BTreeSet<_> = offered().map(|(_, command)| command.name).collect();
    assert_eq!(names.len(), offered().count());
}

#[test]
fn no_two_commands_are_in_each_others_way() {
    for scheme in Scheme::ALL {
        let keymap = keymap(scheme);
        let keyed: Vec<_> = all()
            .flat_map(|(place, command)| {
                let keys = command.keys(&keymap).into_iter().map(str::to_owned);
                keys.map(move |keys| (place, command.id, keys)).collect::<Vec<_>>()
            })
            .collect();
        for (at, (place, id, keys)) in keyed.iter().enumerate() {
            let met = keyed.iter().skip(at + 1).filter(|(other, ..)| place.clashes(*other));
            let clashing: Vec<_> = met.filter(|(.., has)| clash(keys, has)).collect();
            assert!(clashing.is_empty(), "{id} {keys} in {}: {clashing:?}", scheme.name());
        }
    }
}

#[test]
fn the_other_set_only_names_commands_there_are() {
    let (own, other) = (keymap(Scheme::Own), keymap(Scheme::Lightroom));
    let differ = all().filter(|(_, command)| command.keys(&own) != command.keys(&other)).count();
    assert_eq!(differ, crate::app::keymap::others().count());
}

#[test]
fn commands_with_nothing_to_do_are_not_offered() {
    let app = App::default();
    let names: Vec<_> = offered(&app.library, &[]).map(|(command, _)| command.id).collect();
    assert!(!names.contains(&"grid.open") && names.contains(&"grid.all"));
    assert!(!names.contains(&"photo.next") && !names.contains(&"sort.keep"));
}
