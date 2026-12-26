//! Copies go into folders like those the library has.

use super::*;

fn layout(model: &Model) -> Layout {
    model.setup_snapshot().layout
}

#[test]
fn a_library_picked_is_looked_at_and_its_folders_are_followed() {
    let mut model = Model::default();
    let commands = model.step(Msg::Picked(Side::Library, "/photos".into()));
    assert!(matches!(&commands[..], [Cmd::LookAt(library)] if library == Path::new("/photos")));
    drop(model.step(seen(Some(Layout::Day), None)));
    assert_eq!(layout(&model), Layout::Day);
    drop(model.step(seen(None, None)));
    assert_eq!(layout(&model), Layout::Day, "folders of no kind change nothing");
    let elsewhere = Seen { library: "/other".into(), layout: Some(Layout::Year), free: None };
    drop(model.step(Msg::LibrarySeen(elsewhere)));
    assert_eq!(layout(&model), Layout::Day, "that was another library");
}

#[test]
fn a_layout_chosen_by_hand_stays_until_another_library_is_picked() {
    let mut model = chosen();
    drop(model.step(Msg::ChooseLayout(Layout::Year)));
    drop(model.step(seen(Some(Layout::Day), None)));
    assert_eq!(layout(&model), Layout::Year);
    drop(model.step(Msg::Picked(Side::Library, "/photos".into())));
    drop(model.step(seen(Some(Layout::Day), None)));
    assert_eq!(layout(&model), Layout::Day);
}

#[test]
fn folders_first_seen_while_scanning_are_followed_too() {
    let copies_to = |by_hand: bool| {
        let mut model = chosen();
        if by_hand {
            drop(model.step(Msg::ChooseLayout(Layout::YearDay)));
        }
        drop(model.step(Msg::StartScan));
        drop(model.step(seen(Some(Layout::Day), None)));
        drop(model.step(Msg::ScanEnded(ScanEnd::Done(Box::new(scan_with(1, 0, 0))))));
        findings(&model).request.layout
    };
    assert_eq!((copies_to(false), copies_to(true)), (Layout::Day, Layout::YearDay));
}

#[test]
fn picking_another_folder_takes_back_why_the_last_scan_failed() {
    for side in [Side::Library, Side::Takeout] {
        let mut model = chosen();
        drop(model.step(Msg::StartScan));
        drop(model.step(Msg::ScanEnded(ScanEnd::Failed("it is gone".into()))));
        assert_eq!(model.setup_snapshot().problem.as_deref(), Some("it is gone"));
        drop(model.step(Msg::Picked(side, "/elsewhere".into())));
        assert_eq!(model.setup_snapshot().problem, None);
    }
}
