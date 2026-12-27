//! Starting the app itself, where it has no screen to show a window on.
#![cfg(target_os = "linux")]

use std::io;
use std::path::Path;
use std::process::{Command, Output};

fn start(home: &Path, args: &[&str]) -> io::Result<Output> {
    let mut app = Command::new(env!("CARGO_BIN_EXE_original-sin"));
    for screen in ["DISPLAY", "WAYLAND_DISPLAY", "WAYLAND_SOCKET"] {
        app.env_remove(screen);
    }
    app.args(args).env("XDG_DATA_HOME", home).output()
}

#[test]
fn the_app_marks_its_window_open_and_fails_without_a_screen() {
    let home = tempfile::tempdir().expect("temp");
    let output = start(home.path(), &[]).expect("started");
    assert!(!output.status.success(), "{output:?}");
    assert!(home.path().join("originalsin/open-windows").is_file());
}

#[test]
fn an_installer_s_question_opens_no_window() {
    let home = tempfile::tempdir().expect("temp");
    let output = start(home.path(), &["--veloapp-obsolete", "1.0.0"]).expect("started");
    assert!(output.status.success(), "{output:?}");
    assert!(!home.path().join("originalsin").exists());
}
