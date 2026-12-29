use super::*;

fn member(key: &str, look: &str) -> Member {
    Member { key: key.to_owned(), look: look.to_owned() }
}

fn ids(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

/// A share that has sent `a.jpg` as file 1 and `b.jpg` as file 2, and
/// brought in file 9 as `Shared albums/Trip/c.jpg`.
fn shared() -> Share {
    let mut share = Share::new(ids(&["ann@example.com"]), true);
    share.folder = "folder".to_owned();
    share.sent_copy("a.jpg", "1", "look a");
    share.sent_copy("b.jpg", "2", "look b");
    share.received_file("9", "Shared albums/Trip/c.jpg");
    share
}

#[test]
fn a_new_share_sends_every_photo() {
    let share = Share::new(ids(&["ann@example.com"]), false);
    let plan = share.plan(&[member("a.jpg", "x"), member("b.jpg", "y")], &BTreeSet::new());
    let expected = Plan { send: vec!["a.jpg".into(), "b.jpg".into()], ..Plan::default() };
    assert_eq!(plan, expected);
}

#[test]
fn an_album_in_step_with_its_folder_has_nothing_to_do() {
    let members = [member("a.jpg", "look a"), member("b.jpg", "look b")];
    let members = [&members[..], &[member("Shared albums/Trip/c.jpg", "any")]].concat();
    assert_eq!(shared().plan(&members, &ids(&["1", "2", "9"])), Plan::default());
}

#[test]
fn added_changed_and_removed_photos_are_sent_replaced_and_binned() {
    let members = [member("a.jpg", "edited"), member("d.jpg", "look d")];
    let plan = shared().plan(&members, &ids(&["1", "2", "9"]));
    assert_eq!(plan.send, ["a.jpg", "d.jpg"]);
    assert_eq!(plan.remove, ["1", "2"], "the old copy of a, and b taken out");
    assert_eq!(plan.fetch, Vec::<String>::new());
}

#[test]
fn photos_others_add_are_fetched_once_and_never_sent_back() {
    let members = [member("a.jpg", "look a"), member("b.jpg", "look b")];
    let plan = shared().plan(&members, &ids(&["1", "2", "7", "9"]));
    assert_eq!(plan, Plan { fetch: vec!["7".into()], ..Plan::default() });
    let mut share = shared();
    share.received_file("7", "Shared albums/Trip/e.jpg");
    let with_it = [&members[..], &[member("Shared albums/Trip/e.jpg", "x")]].concat();
    assert_eq!(share.plan(&with_it, &ids(&["1", "2", "7", "9"])), Plan::default());
}

#[test]
fn moved_photos_are_neither_sent_again_nor_sent_back() {
    let mut shares = Shares::default();
    shares.set("Trip", shared());
    let moves = [("a.jpg", "2024/a.jpg"), ("Shared albums/Trip/c.jpg", "beach.jpg")];
    for (from, to) in moves {
        shares.relocate(Path::new(from), Path::new(to));
    }
    let mut other = shared();
    other.relocate(Path::new("a.jpg"), Path::new("2024/a.jpg"));
    assert_eq!(other.received, shared().received, "only the one that moved");
    let members = [("2024/a.jpg", "look a"), ("b.jpg", "look b"), ("beach.jpg", "any")];
    let members = members.map(|(key, look)| member(key, look));
    let there = ids(&["1", "2", "9"]);
    assert_eq!(shares.get("Trip").expect("shared").plan(&members, &there), Plan::default());
    for (from, to) in moves {
        shares.relocate(Path::new(to), Path::new(from));
    }
    assert_eq!(shares.get("Trip"), Some(&shared()), "and back, when a move failed");
}

#[test]
fn a_copy_gone_from_the_folder_is_sent_again() {
    let members = [member("a.jpg", "look a"), member("b.jpg", "look b")];
    let plan = shared().plan(&members, &ids(&["2", "9"]));
    assert_eq!((plan.send, plan.remove), (vec!["a.jpg".to_owned()], Vec::new()));
}

#[test]
fn what_was_done_is_noted() {
    let mut share = shared();
    share.removed("2");
    share.sent_copy("a.jpg", "5", "edited");
    assert_eq!(share.sent.keys().collect::<Vec<_>>(), ["a.jpg"]);
    assert_eq!(share.sent["a.jpg"], Sent { id: "5".into(), look: "edited".into() });
    let mut gone = shared();
    gone.forget_gone(&[member("a.jpg", "look a")], &ids(&["1", "2"]));
    assert_eq!(gone.sent.len(), 2, "b's copy is still there to bin");
    gone.forget_gone(&[member("a.jpg", "look a")], &ids(&["1"]));
    assert_eq!(gone.sent.keys().collect::<Vec<_>>(), ["a.jpg"]);
}

#[test]
fn shares_are_kept_as_json_and_two_copies_merge() {
    let mut shares = Shares::default();
    shares.set("Trip", shared());
    assert_eq!(Shares::from_json(&shares.to_json()), shares);
    assert_eq!(Shares::from_json("not json"), Shares::default());
    let mut other = Shares::default();
    let mut theirs = Share::new(ids(&["bob@example.com"]), false);
    theirs.sent_copy("z.jpg", "8", "look z");
    theirs.sent_copy("a.jpg", "6", "other");
    other.set("Trip", theirs);
    other.set("Party", Share::new(ids(&["cy@example.com"]), false));
    shares.merge(other);
    assert_eq!(shares.names().collect::<Vec<_>>(), ["Party", "Trip"]);
    let trip = shares.get("Trip").expect("kept");
    assert_eq!(trip.people, ids(&["ann@example.com", "bob@example.com"]));
    assert_eq!((trip.sent["a.jpg"].id.as_str(), trip.sent["z.jpg"].id.as_str()), ("1", "8"));
    assert_eq!((trip.folder.as_str(), trip.can_add), ("folder", false));
    assert!(shares.stop("Party").is_some() && shares.get("Party").is_none());
}

#[test]
fn each_person_is_told_once_and_a_renamed_album_stays_shared() {
    let mut share = Share::new(ids(&["ann@example.com", "bob@example.com"]), false);
    share.told.insert("ann@example.com".into());
    assert_eq!(share.untold(), ["bob@example.com"]);
    let mut shares = Shares::default();
    assert!(shares.is_empty());
    shares.set("Trip", share);
    shares.rename("Trip", "Summer");
    shares.rename("Missing", "Other");
    assert_eq!(shares.names().collect::<Vec<_>>(), ["Summer"]);
    let mut other = Shares::default();
    let mut theirs = Share::new(ids(&["bob@example.com"]), false);
    theirs.told.insert("bob@example.com".into());
    other.set("Summer", theirs);
    shares.merge(other);
    assert!(shares.get("Summer").is_some_and(|share| share.untold().is_empty()));
}

#[test]
fn a_replaced_copy_that_could_not_be_binned_is_binned_later_and_never_fetched() {
    let mut share = shared();
    share.sent_copy("a.jpg", "5", "edited");
    assert_eq!(share.stale, ids(&["1"]), "a's old copy is still in the folder");
    let members = [member("a.jpg", "edited"), member("b.jpg", "look b")];
    let plan = share.plan(&members, &ids(&["1", "2", "5"]));
    assert_eq!((plan.send.len(), plan.remove, plan.fetch.len()), (0, vec!["1".to_owned()], 0));
    share.removed("1");
    assert_eq!(share.stale, BTreeSet::new());
    share.sent_copy("a.jpg", "5", "edited");
    assert_eq!(share.stale, BTreeSet::new(), "sending the same copy again replaces nothing");
}

#[test]
fn copies_two_computers_each_sent_are_never_fetched_as_family_photos() {
    let (mut here, mut there) = (shared(), shared());
    here.sent_copy("a.jpg", "5", "edited here");
    there.sent_copy("a.jpg", "6", "edited there");
    let (mut shares, mut other) = (Shares::default(), Shares::default());
    shares.set("Trip", here);
    other.set("Trip", there);
    shares.merge(other);
    let trip = shares.get("Trip").expect("kept");
    assert_eq!(trip.sent["a.jpg"].id, "5", "this computer's copy is kept");
    assert_eq!(trip.stale, ids(&["1", "6"]), "the copies replaced on either are stale");
    let members = [member("a.jpg", "edited here"), member("b.jpg", "look b")];
    let plan = trip.plan(&members, &ids(&["1", "2", "5", "6", "9"]));
    assert_eq!(plan.remove, ["1", "6"]);
    assert_eq!((plan.send.len(), plan.fetch.len()), (0, 0), "nothing of ours is fetched");
}
