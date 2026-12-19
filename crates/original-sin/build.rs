//! Builds the icon, and the name Windows shows in "Open with", into the
//! Windows program. Other platforms need nothing here.

use std::process::ExitCode;

const ICON: &str = "../../packaging/icon/original-sin.ico";

#[expect(clippy::print_stderr, reason = "a build script reports through cargo's output")]
fn main() -> ExitCode {
    println!("cargo:rerun-if-changed={ICON}");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return ExitCode::SUCCESS;
    }
    let mut resource = winresource::WindowsResource::new();
    resource
        .set_icon(ICON)
        .set("FileDescription", "Original Sin")
        .set("ProductName", "Original Sin")
        .set("LegalCopyright", "Copyright (c) 2026 gsharad007. All rights reserved.");
    match resource.compile() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("the Windows icon and name could not be built in: {error}");
            ExitCode::FAILURE
        }
    }
}
