//! What is shown of a file while deciding on it.

use super::*;

#[test]
fn a_file_in_doubt_is_shown_with_the_library_photo_it_may_be() {
    let mut scan = scan_with(1, 0, 0);
    let candidates = vec!["2019/a.heic".into()];
    scan.judgements[0].verdict = Verdict::Review { doubt: Doubt::Richer, candidates };
    let mut model = found(scan);
    let asked = model.step(Msg::Show(Filter::Only(Bucket::NeedsReview)));
    let mine = findings(&model).request.library.join("2019/a.heic");
    let loads = |command: &Cmd| matches!(command, Cmd::LoadPreview { path, .. } if *path == mine);
    assert!(asked.iter().any(loads), "{asked:?}");
    drop(model.step(Msg::PreviewReady(mine.clone(), Some(vec![1].into()))));
    assert!(findings(&model).looks.beside.is_for(&mine));
}
