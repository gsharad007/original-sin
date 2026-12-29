//! What tells Windows that the app opens photos: "Open with" and Settings >
//! Default apps list it, and no file type is taken over. The Inno Setup
//! installer writes the same.

use std::path::Path;

use sin_core::MediaKind;

/// What the app's kind of file is called in the registry.
const KIND: &str = "OriginalSin.Photo";
const PROGRAM: &str = "original-sin.exe";
const NAME: &str = "Original Sin";
const ABOUT: &str = "Browse, rate, tag, map, edit and import photos without touching the originals";
const OWN: &str = r"Software\OriginalSin";
const LISTED: &str = r"Software\RegisteredApplications";

/// One text the registry holds for the user.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Entry {
    /// The path of the key below the user's own part of it.
    pub key: String,
    /// The value's name; empty for the key's own text.
    pub name: String,
    /// What the value says.
    pub text: String,
}

impl Entry {
    fn new(key: impl Into<String>, name: impl Into<String>, text: impl Into<String>) -> Self {
        Self { key: key.into(), name: name.into(), text: text.into() }
    }
}

/// The folders of the registry that are the app's alone, and go with it.
#[must_use]
pub fn folders() -> [String; 3] {
    let classes = |name: &str| format!(r"Software\Classes\{name}");
    [classes(KIND), classes(&format!(r"Applications\{PROGRAM}")), OWN.to_owned()]
}

/// Everything the registry is to hold for the app at `program`.
#[must_use]
pub fn entries(program: &str) -> Vec<Entry> {
    let alone = opening(program).into_iter().chain(listing());
    alone.chain(MediaKind::photo_extensions().flat_map(offered)).collect()
}

/// Which copy of the app the registry has open photos, as both installers
/// may have put one on the computer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(any(windows, test)), expect(dead_code, reason = "only Windows has a registry"))]
pub(crate) enum Holder {
    /// None, or one that is gone.
    Nobody,
    Own,
    Another,
}

/// Where the registry keeps the command that opens a photo.
#[cfg_attr(not(any(windows, test)), expect(dead_code, reason = "only Windows has a registry"))]
pub(crate) fn command_key() -> String {
    let [kind, ..] = folders();
    format!(r"{kind}\shell\open\command")
}

/// Whose `command` opens photos, to the copy of the app at `program`.
#[cfg_attr(not(any(windows, test)), expect(dead_code, reason = "only Windows has a registry"))]
pub(crate) fn holder(command: Option<&str>, program: &str) -> Holder {
    match command.and_then(|command| command.split('"').nth(1)) {
        Some(held) if held.eq_ignore_ascii_case(program) => Holder::Own,
        Some(held) if Path::new(held).is_file() => Holder::Another,
        _ => Holder::Nobody,
    }
}

/// How the app at `program` opens a photo.
fn opening(program: &str) -> [Entry; 4] {
    let [kind, app, _] = folders();
    let [kind_command, app_command] = [&kind, &app].map(|key| format!(r"{key}\shell\open\command"));
    let open = format!(r#""{program}" "%1""#);
    [
        Entry::new(format!(r"{kind}\DefaultIcon"), "", format!("{program},0")),
        Entry::new(kind_command, "", &open),
        Entry::new(app_command, "", &open),
        Entry::new(kind, "", "Photo"),
    ]
}

/// What Windows calls the app where it lists it.
fn listing() -> [Entry; 4] {
    let [_, app, own] = folders();
    let able = format!(r"{own}\Capabilities");
    [
        Entry::new(app, "FriendlyAppName", NAME),
        Entry::new(LISTED, NAME, &able),
        Entry::new(&able, "ApplicationName", NAME),
        Entry::new(able, "ApplicationDescription", ABOUT),
    ]
}

/// That the app opens files that end in `extension`.
fn offered(extension: &str) -> [Entry; 3] {
    let [_, app, own] = folders();
    let dotted = format!(".{extension}");
    [
        Entry::new(offers(extension), KIND, ""),
        Entry::new(format!(r"{app}\SupportedTypes"), &dotted, ""),
        Entry::new(format!(r"{own}\Capabilities\FileAssociations"), dotted, KIND),
    ]
}

/// Where Windows keeps which apps open files that end in `extension`.
fn offers(extension: &str) -> String {
    format!(r"Software\Classes\.{extension}\OpenWithProgids")
}

/// The values among other apps' own, each as its key and name.
#[cfg_attr(not(any(windows, test)), expect(dead_code, reason = "only Windows has a registry"))]
pub(crate) fn shared() -> impl Iterator<Item = (String, &'static str)> {
    let offers = MediaKind::photo_extensions().map(|photo| (offers(photo), KIND));
    offers.chain([(LISTED.to_owned(), NAME)])
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    const INNO: &str = include_str!("../../../packaging/windows/original-sin.iss");

    /// The text between the first `before` and the quote after it.
    fn quoted(line: &str, before: &str) -> String {
        let rest = line.split_once(&format!("{before}: \"")).map_or("", |(_, rest)| rest);
        let end = rest.replace("\"\"", "\u{1}");
        let text = end.split('"').next().unwrap_or("").replace('\u{1}', "\"");
        let names = [("{#ProgId}", KIND), ("{#AppExe}", PROGRAM), ("{#AppName}", NAME)];
        names.iter().fold(text, |text, (short, long)| text.replace(short, long))
    }

    #[test]
    fn both_installers_offer_the_app_for_the_same_photos() {
        let written = INNO.lines().filter(|line| line.starts_with("Root: HKA"));
        let always = written.filter(|line| !line.contains("Tasks:"));
        let inno: BTreeSet<Entry> = always
            .map(|line| {
                let [key, name, text] =
                    ["Subkey", "ValueName", "ValueData"].map(|of| quoted(line, of));
                Entry { key, name, text }
            })
            .filter(|entry| entry.key != OWN)
            .collect();
        let ours: BTreeSet<Entry> = entries(r"{app}\original-sin.exe").into_iter().collect();
        let missing: Vec<_> = ours.symmetric_difference(&inno).collect();
        assert!(missing.is_empty(), "only one of them writes {missing:#?}");
        assert!(ours.len() > 60, "{}", ours.len());
    }

    #[test]
    fn a_copy_that_is_still_there_keeps_opening_photos() {
        let folder = tempfile::tempdir().expect("temp");
        let program = |name: &str| folder.path().join(name).display().to_string();
        let [own, other] = ["Own.exe", "other.exe"].map(program);
        let command = |of: &str| {
            let written = entries(of).into_iter().find(|entry| entry.key == command_key());
            written.expect("a command").text
        };
        assert_eq!(holder(None, &own), Holder::Nobody);
        assert_eq!(holder(Some("rubbish"), &own), Holder::Nobody);
        assert_eq!(holder(Some(&command(&other)), &own), Holder::Nobody, "it is gone");
        std::fs::write(&other, "").expect("installed");
        assert_eq!(holder(Some(&command(&other)), &own), Holder::Another);
        assert_eq!(holder(Some(&command(&own)), &own.to_uppercase()), Holder::Own);
    }

    #[test]
    fn all_that_was_written_goes_and_nothing_of_other_apps() {
        let shared: Vec<_> = shared().collect();
        let is_shared = |entry: &Entry| {
            shared.iter().any(|(key, name)| (key, *name) == (&entry.key, entry.name.as_str()))
        };
        let is_own = |entry: &Entry| folders().iter().any(|own| entry.key.starts_with(own));
        let all = entries("x");
        for entry in &all {
            assert!(is_own(entry) != is_shared(entry), "{entry:?}");
        }
        assert_eq!(all.iter().filter(|entry| is_shared(entry)).count(), shared.len());
        assert!(folders().iter().all(|own| all.iter().any(|entry| entry.key.starts_with(own))));
    }
}
