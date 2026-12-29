use super::testing::library;
use super::*;
use crate::app::tasks::Kind;

#[test]
fn edits_go_to_the_viewer_then_the_selection_then_the_focus() {
    let mut library = library(&["a.jpg", "b.jpg", "c.jpg"]);
    library.focus = Some(2);
    assert_eq!(library.targets(), [2]);
    library.selected = [0, 1].into();
    assert_eq!(library.targets(), [0, 1]);
    library.viewer = Some(Viewer::new(1));
    assert_eq!((library.targets(), library.current()), (vec![1], Some(1)));
}

#[test]
fn background_commands_name_the_kind_of_work_they_start() {
    let root = PathBuf::from("/lib");
    let ahead = Cmd::MakeThumbnails(Making {
        root: root.clone(),
        photos: Vec::new(),
        limit: 0,
        large: false,
    });
    let looks = Cmd::Analyse { root, photos: Vec::new() };
    let kinds = [ahead.kind(), looks.kind(), Cmd::Places.kind(), Cmd::PickGpx.kind()];
    assert_eq!(kinds, [Some(Kind::Thumbnails), Some(Kind::LookAlikes), Some(Kind::Places), None]);
}

#[test]
fn a_new_library_is_closed() {
    let library = Library::default();
    assert!(!library.is_open() && library.targets().is_empty() && library.current().is_none());
}
