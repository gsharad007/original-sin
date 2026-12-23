//! Whom Drive shares an album's folder with, made to match the dialog.

use super::*;

const LISTED: &str = r#"{"permissions":[
    {"id":"ME","role":"owner","emailAddress":"me@example.com"},
    {"id":"A","role":"writer","emailAddress":"ann@example.com"},
    {"id":"B","role":"writer","emailAddress":"b.ob@example.com"}]}"#;

/// Drive's side, with what it answers when asked to change a permission.
fn sharing(answer: &'static [u8]) -> Arc<Script> {
    let mut answers = Arc::try_unwrap(drive()).ok().expect("one owner").0;
    let rules = [("/permissions/", answer), ("pageSize=100", LISTED.as_bytes())];
    answers.splice(0..0, rules.map(|(needle, body)| (needle, body.to_vec())));
    Arc::new(Script(answers, Mutex::new(Vec::new())))
}

/// Trip, told to Ann and Bob, now for Ann alone and only to look at,
/// brought up to date: how that went, and what was asked of whose
/// permission.
fn narrowed(web: &Arc<Script>, bob: &str) -> (Update, Vec<String>) {
    let (root, mut shell) = shell_over(web.clone());
    let mut job = trip(root.path(), "F1");
    let share = &mut job.albums[0].share;
    share.granted("bob@example.com", Grant { id: bob.into(), can_add: true });
    share.set_people(["ann@example.com".to_owned()].into(), false);
    let (_, done) = updated(&mut shell, job);
    let update = done.expect("updated").remove(0);
    let asked = web.1.lock().expect("lock").clone();
    let changed = asked.iter().filter_map(|url| url.split_once("/permissions/"));
    (update, changed.map(|(_, rest)| rest.chars().take(1).collect()).collect())
}

#[test]
fn drive_stops_sharing_with_those_taken_off_and_changes_what_others_may_do() {
    let (update, changed) = narrowed(&sharing(br#"{"id":"A"}"#), "B");
    assert_eq!(update.failed, Vec::<String>::new());
    assert_eq!(changed, ["B", "A"], "Bob by his permission's id, under another address");
    let share = &update.share;
    assert!(share.unwanted().is_empty() && share.outdated().is_empty());
    assert!(share.revoked.contains("bob@example.com"));
}

#[test]
fn what_drive_refuses_is_told_and_tried_again() {
    let (update, _) = narrowed(&sharing(b"!refused"), "B");
    assert_eq!(update.failed.len(), 2, "{:?}", update.failed);
    assert!(update.failed[0].starts_with("Trip: no longer sharing with bob@example.com: "));
    assert_eq!(update.share.unwanted(), ["bob@example.com"]);
    assert_eq!(update.share.outdated(), ["ann@example.com"]);
}

#[test]
fn someone_drive_does_not_list_is_told_of_unless_known_to_have_been_there() {
    let (update, changed) = narrowed(&sharing(br#"{"id":"A"}"#), "");
    assert!(update.failed[0].contains("does not list bob@example.com"), "{:?}", update.failed);
    assert_eq!((update.failed.len(), changed), (1, vec!["A".to_owned()]));
    let (update, _) = narrowed(&sharing(br#"{"id":"A"}"#), "TAKEN OFF IN DRIVE");
    assert_eq!(update.failed, Vec::<String>::new());
    assert_eq!(update.share.unwanted(), Vec::<String>::new());
}
