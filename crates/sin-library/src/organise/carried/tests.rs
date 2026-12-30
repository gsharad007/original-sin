use super::super::tests::{library, there};
use super::*;

#[test]
fn moving_onto_an_existing_file_fails_without_harm() {
    let root = library(&["a.jpg", "b.jpg"]);
    let (a, b) = (root.path().join("a.jpg"), root.path().join("b.jpg"));
    assert_eq!(move_new(&a, &b).map_err(|e| e.kind()), Err(io::ErrorKind::AlreadyExists));
    assert!(a.is_file() && b.is_file());
    assert!(copy_new(&a, &b).is_err());
}

#[test]
fn sidecars_already_carried_go_back_when_a_later_one_fails() {
    let root = library(&["a.jpg.xmp", "a.xmp"]);
    let at = |name: &str| root.path().join(name);
    let carried = [
        Carried { from: at("a.jpg.xmp"), to: at("b.jpg.xmp"), way: Way::Move },
        Carried { from: at("a.xmp"), to: at("b.xmp"), way: Way::Copy },
        Carried { from: at("gone.xmp"), to: at("c.xmp"), way: Way::Copy },
    ];
    assert!(carry(&carried).is_err_and(|why| why.contains("gone.xmp")));
    assert!(there(&root, "a.jpg.xmp") && there(&root, "a.xmp"));
    assert!(!there(&root, "b.jpg.xmp") && !there(&root, "b.xmp"));
    let shared = Carried { from: at("a.xmp"), to: at("a.jpg.xmp"), way: Way::Leave };
    let gone = Carried { from: at("gone.xmp"), to: at("c.xmp"), way: Way::Copy };
    assert!(carry(&[shared, gone]).is_err() && there(&root, "a.xmp"), "it is put back");
}

#[test]
fn what_cannot_be_linked_is_renamed_but_never_over_a_file() {
    let root = library(&["taken.jpg"]);
    let folder = root.path().join("folder");
    fs::create_dir(&folder).expect("folder");
    let taken = move_new(&folder, &root.path().join("taken.jpg"));
    assert_eq!(taken.map_err(|e| e.kind()), Err(io::ErrorKind::AlreadyExists));
    assert!(move_new(&folder, &root.path().join("moved")).is_ok());
    assert!(root.path().join("moved").is_dir());
}

#[test]
fn a_sidecar_that_is_where_it_should_be_stays_there_and_back() {
    let root = library(&["a.xmp"]);
    let at = root.path().join("a.xmp");
    let carried = Carried::new((at.clone(), at), false, true);
    assert!(carried.bring().is_ok() && there(&root, "a.xmp"));
    assert!(carried.bring_back().is_ok() && there(&root, "a.xmp"));
}
