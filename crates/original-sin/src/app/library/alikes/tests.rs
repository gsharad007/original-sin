use sin_catalog::{Edit, Flag, Tag};
use sin_core::VisualHash;

use super::super::browse;
use super::super::organise::Msg as Organise;
use super::super::testing::{entry, opened};
use super::*;

/// Two files with one picture, one more that may hold it too, and a photo
/// a little like them.
fn copies() -> Library {
    let look = |name: &str, content: u8, bits| {
        let mut entry = entry(name, "2024:03:01 10:00:00");
        entry.facts.content = ContentHash::from_bytes([content; 32]);
        entry.facts.visual = Some(VisualHash::from_bits(bits));
        entry.facts.shape = sin_core::Dimensions::try_new(400, 300);
        entry
    };
    let mut tagged = look("copy.jpg", 1, 0);
    tagged.meta = Edit::AddTag(Tag::parse("sea").expect("tag")).applied(&tagged.meta).into();
    let near = look("near.jpg", 3, 0x3FF);
    opened(vec![look("best.jpg", 1, 0), tagged, look("maybe.jpg", 2, 0), near])
}

fn shown(library: &Library) -> Vec<String> {
    let entries = library.shown.iter().filter_map(|&at| library.catalog.get(at));
    entries.map(sin_catalog::Entry::name).collect()
}

fn show(library: &mut Library) -> Vec<Cmd> {
    library.on(browse::Msg::Show(Collection::Duplicates).into())
}

fn asked(commands: &[Cmd]) -> &[(PathBuf, ContentHash)] {
    match commands {
        [Cmd::ReadPictures(reading)] => &reading.photos,
        other => panic!("{other:?}"),
    }
}

#[test]
fn showing_copies_reads_the_pictures_that_may_be_the_same() {
    let mut library = copies();
    let commands = show(&mut library);
    let photos = asked(&commands);
    assert_eq!(photos.len(), 2, "one of the two identical files is enough: {photos:?}");
    assert!(show(&mut library).is_empty(), "they are being read");
    let picture = ContentHash::from_bytes([9; 32]);
    let found = photos.iter().map(|(_, content)| (*content, picture)).collect();
    assert_eq!(library.alikes(Msg::Pictures(found)), []);
    let kin: Vec<Option<Kin>> = library.shown.iter().map(|&at| library.kin_shown(at)).collect();
    assert_eq!(kin.iter().flatten().filter(|kin| **kin == Kin::Details).count(), 1);
    assert_eq!(library.best_shots.len(), 1);
    assert!(show(&mut library).is_empty(), "all is known");
}

#[test]
fn how_alike_copies_must_be_is_picked_and_kept() {
    let mut library = copies();
    drop(show(&mut library));
    assert_eq!(shown(&library).len(), 3);
    drop(library.on(Msg::Likeness(Likeness::Loose).into()));
    assert_eq!(shown(&library).len(), 4);
    drop(library.on(Msg::Likeness(Likeness::Exact).into()));
    assert_eq!(shown(&library).len(), 2);
    let catalog = library.catalog.clone();
    library.adopt(catalog, None);
    assert_eq!((library.alikes.likeness, shown(&library).len()), (Likeness::Exact, 2));
}

#[test]
fn spare_copies_are_rejected_only_after_a_yes_and_can_be_undone() {
    let mut library = copies();
    drop(show(&mut library));
    let flags = |library: &Library| {
        library.catalog.entries().iter().filter(|e| e.meta.flag == Flag::Rejected).count()
    };
    assert_eq!(library.alikes(Msg::AskSpares), []);
    let ask = library.organising.ask.clone().expect("asked");
    assert_eq!((ask.question.as_str(), ask.job), ("Reject 1 spare copy?", Asked::Spares));
    assert_eq!(flags(&library), 0, "nothing before the yes");
    drop(library.on(Organise::Cancel.into()));
    assert_eq!((flags(&library), library.organising.asking()), (0, false));
    drop(library.on(Msg::AskSpares.into()));
    let commands = library.on(Organise::Confirm.into());
    assert!(matches!(commands[..], [Cmd::Write { .. }, ..]), "{commands:?}");
    assert_eq!((flags(&library), library.spares().len()), (1, 0));
    drop(library.on(Msg::AskSpares.into()));
    assert!(library.notice.clone().unwrap_or_default().starts_with("There are no spare"));
    drop(library.undo());
    assert_eq!(flags(&library), 0);
}

#[test]
fn no_copy_is_spare_while_the_better_one_is_on_a_disk_not_plugged_in() {
    let mut library = copies();
    assert_eq!(library.spares().len(), 1);
    library.folders = vec![("copy.jpg".into(), false)];
    drop(library.on(Msg::AskSpares.into()));
    assert!(!library.organising.asking());
    library.folders = vec![("copy.jpg".into(), true)];
    drop(library.on(Msg::AskSpares.into()));
    assert!(library.organising.asking(), "once it is back");
}

#[test]
fn the_best_copy_is_chosen_anew_by_what_was_said_when_copies_are_opened() {
    let mut library = copies();
    drop(show(&mut library));
    let best = |library: &Library| library.best_shots.iter().copied().collect::<Vec<_>>();
    let before = best(&library);
    let group = library.catalog.copies().groups[0].clone();
    let other = *group.last().expect("two");
    library.focus = Some(other);
    library.selected = [other].into();
    let order = library.shown.clone();
    let picked = crate::app::library::edit::Msg::Apply(Edit::Flag(Flag::Picked));
    drop(library.edit(picked));
    assert_eq!((best(&library), &library.shown), (before, &order), "nothing moves while shown");
    drop(show(&mut library));
    assert!(library.best_shots.contains(&other));
    assert_eq!(library.catalog.copies().kin.get(&other), None);
}
