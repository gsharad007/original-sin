use super::*;

#[test]
fn a_copy_is_never_written_into_a_file_that_is_there() {
    let folder = tempfile::tempdir().expect("temp");
    let partial = folder.path().join("p");
    fs::write(&partial, b"another's").expect("write");
    assert!(write_stream(&mut &b"mine"[..], &partial).is_err());
    assert_eq!(fs::read(&partial).expect("read"), b"another's");
}

#[test]
fn only_a_full_disk_ends_the_copying() {
    let outcome = |result| Outcome { job: crate::fixture::job("a.jpg"), result };
    let io = |kind: io::ErrorKind| Err(CopyError::Io(kind.into()));
    assert!(outcome(io(io::ErrorKind::StorageFull)).is_out_of_room());
    assert!(outcome(io(io::ErrorKind::QuotaExceeded)).is_out_of_room());
    let details = CopyError::Details(io::ErrorKind::StorageFull.into());
    assert!(outcome(Err(details)).is_out_of_room());
    assert!(!outcome(io(io::ErrorKind::NotFound)).is_out_of_room());
    assert!(!outcome(Ok(Copied { details_kept: false })).is_out_of_room());
}
