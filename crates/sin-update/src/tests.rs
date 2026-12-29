use std::collections::BTreeMap;
use std::fs;

use super::*;

const FILES: &str = "https://github.com/a/b/releases/download/v1.1.0";

/// What GitHub says of `version` on the page of 1.1.0.
fn told(version: &str) -> Release {
    let page = "https://github.com/a/b/releases/tag/v1.1.0".to_owned();
    Release { version: version.to_owned(), page }
}

/// The network, with only these files on it.
struct Files(BTreeMap<String, Vec<u8>>);

impl Transport for Files {
    fn fetch(&self, request: &Request) -> Result<Vec<u8>, Failure> {
        let missing = || Failure::Status(404, request.url.clone());
        self.0.get(&request.url).cloned().ok_or_else(missing)
    }
}

/// A release of 1.1.0 as Velopack makes one, whose package holds `package`
/// where `listed` was published.
fn release(listed: &[u8], package: &[u8]) -> Files {
    let list = format!(
        "{{\"Assets\":[\
            {{\"FileName\":\"OriginalSin-1.1.0-delta.nupkg\",\"SHA256\":\"\",\"Size\":1}},\
            {{\"FileName\":\"OriginalSin-1.1.0-full.nupkg\",\"SHA256\":\"{}\",\"Size\":{}}}]}}",
        checked::sum(listed).to_uppercase(),
        listed.len(),
    );
    Files(BTreeMap::from([
        (format!("{FILES}/releases.win.json"), list.into_bytes()),
        (format!("{FILES}/OriginalSin-1.1.0-full.nupkg"), package.to_vec()),
    ]))
}

/// The app as Velopack installs it in `folder`, with an updater that keeps
/// what it is told.
fn installed(folder: &Path) -> Installed {
    let current = folder.join("current");
    fs::create_dir_all(&current).expect("current");
    let program = current.join("original-sin.exe");
    assert_eq!(Installed::of(&program), None, "no sign of Velopack");
    fs::write(current.join("sq.version"), "").expect("manifest");
    assert_eq!(Installed::of(&program), None, "no updater");
    let updater = folder.join("Update.exe");
    fs::write(&updater, "#!/bin/sh\necho \"$@\" > told.new\nmv told.new told\n").expect("updater");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&updater, fs::Permissions::from_mode(0o755)).expect("runs");
    }
    Installed::of(&program).expect("installed")
}

/// Set for the copy of these tests that runs as Velopack would install it.
const COPY: &str = "SIN_UPDATE_TEST_COPY";

#[test]
fn a_copy_knows_whether_velopack_installed_it() {
    if std::env::var_os(COPY).is_some() {
        assert!(Installed::find().is_some());
        return;
    }
    assert_eq!(Installed::find(), None);
    let folder = tempfile::tempdir().expect("temp");
    let copy = installed(folder.path()).root.join("current/original-sin.exe");
    fs::copy(std::env::current_exe().expect("this program"), &copy).expect("copied");
    let own = ["--exact", "tests::a_copy_knows_whether_velopack_installed_it"];
    let output = Command::new(copy).args(own).env(COPY, "1").output().expect("run");
    let said = String::from_utf8_lossy(&output.stdout).into_owned();
    assert!(output.status.success() && said.contains("1 passed"), "{said}");
}

#[test]
fn only_the_installer_s_own_questions_end_the_app() {
    let asked = |args: &[&str]| begin(args.iter().map(Into::into));
    assert!(asked(&["--veloapp-obsolete", "1.0.0"]));
    for opened in [&[][..], &["a.jpg"], &["a.jpg", "b.jpg"], &["--veloapp-obsolete"]] {
        assert!(!asked(opened), "{opened:?}");
    }
    if cfg!(not(windows)) {
        for args in ["install", "updated", "uninstall"].map(|on| format!("--veloapp-{on}")) {
            assert!(asked(&[&args, "1.0.0"]), "{args}");
        }
    }
}

#[test]
fn a_version_is_fetched_whole_or_not_at_all() {
    let folder = tempfile::tempdir().expect("temp");
    let app = installed(folder.path());
    let fetch = |web: &Files, version| app.fetch(web, &told(version));
    let whole = release(b"package", b"package");
    assert!(matches!(fetch(&whole, "1.2.0"), Err(Failure::Format(_))), "not listed");
    assert!(matches!(fetch(&release(b"package", b"packagf"), "1.1.0"), Err(Failure::Format(_))));
    assert!(matches!(fetch(&Files(BTreeMap::new()), "1.1.0"), Err(Failure::Status(404, _))));
    assert_eq!(app.fetched("1.0.0"), None);
    fetch(&whole, "1.1.0").expect("fetched");
    let file = folder.path().join("packages/OriginalSin-1.1.0-full.nupkg");
    assert_eq!(fs::read(&file).expect("read"), b"package");
    assert_eq!(app.fetched("1.0.0"), Some(file));
    assert_eq!(app.fetched("1.1.0"), None, "this very version");
}

#[test]
fn the_newest_of_several_is_installed_and_other_files_never() {
    let folder = tempfile::tempdir().expect("temp");
    let app = installed(folder.path());
    let packages = folder.path().join("packages");
    fs::create_dir_all(&packages).expect("packages");
    for name in ["Other-4.0.0-full", "OriginalSin-3.0.0-delta"].map(|name| format!("{name}.nupkg"))
    {
        fs::write(packages.join(name), "").expect("not ours to install");
    }
    fs::write(packages.join("OriginalSin-2.0.0-full.partial"), "").expect("half a package");
    let versions: Vec<String> = (1..12).map(|minor| format!("1.{minor}.0")).collect();
    for version in &versions {
        fs::write(packages.join(package(version)), "").expect("package");
    }
    for version in versions.iter().rev() {
        let newest = packages.join(package(version));
        assert_eq!(app.fetched("1.0.0").as_ref(), Some(&newest));
        fs::remove_file(newest).expect("gone");
    }
    assert_eq!(app.fetched("1.0.0"), None);
}

#[cfg(unix)]
#[test]
fn what_was_fetched_is_installed_once_the_app_has_ended() {
    let folder = tempfile::tempdir().expect("temp");
    let app = installed(folder.path());
    let windows = folder.path().join("windows");
    let window = || Window::open(&windows).ok();
    assert!(!finish(window(), Some(&app), "1.0.0"), "not asked for");
    app.fetch(&release(b"package", b"package"), &told("1.1.0")).expect("fetched");
    let other = window();
    assert!(!finish(window(), Some(&app), "1.0.0"), "another window is open");
    drop(other);
    assert!(!finish(window(), None, "1.0.0"), "Velopack did not install this copy");
    assert!(!finish(window(), Some(&app), "1.1.0"), "this very version");
    assert!(finish(window(), Some(&app), "1.0.0"));
    let told = folder.path().join("told");
    let mut looks = 0..500;
    while !told.exists() {
        assert!(looks.next().is_some(), "the updater was not started");
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    let package = folder.path().join("packages/OriginalSin-1.1.0-full.nupkg");
    let (own, package) = (std::process::id(), package.display());
    let asked = format!("apply --silent --norestart --waitPid {own} --package {package}\n");
    assert_eq!(fs::read_to_string(told).expect("told"), asked);
}
