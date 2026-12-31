//! What needs the user comes first in the list of what was found.

use super::*;

#[test]
fn files_to_decide_on_come_first_then_new_ones_and_those_there_already_last() {
    let mut model = found(scan_with(2, 1, 2));
    let all = ["t/d0.jpg", "t/d1.jpg", "t/i0.jpg", "t/i1.jpg", "t/c0.jpg"];
    assert_eq!(listed(&model), all, "though they were read in another order");
    let rows = all.map(|path| findings(&model).row_of(Path::new(path)));
    assert_eq!(rows, [0, 1, 2, 3, 4].map(Some));
    select(&mut model, "t/d1.jpg");
    drop(model.step(Msg::Decide(Choice::KeepOriginal)));
    assert_eq!(picked(&model), Some(Path::new("t/i0.jpg")), "the one below it in the list");
    let next = |path: Option<&str>| findings(&model).next_pending(path.map(Path::new));
    assert_eq!(next(None), Some("t/d0.jpg".into()));
    assert_eq!(next(Some("t/i0.jpg")), Some("t/d0.jpg".into()), "round to the start");
}
