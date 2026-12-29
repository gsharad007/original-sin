//! Names that files can have on every system, Windows being the strictest.

use std::ffi::OsString;

/// What Windows calls devices by, whatever comes after a dot.
const DEVICES: [&str; 4] = ["con", "prn", "aux", "nul"];

/// The name with `_` in place of what some system does not allow. A zip may
/// hold a name that Windows cannot give a file, or would give another one.
pub(super) fn portable(name: OsString) -> OsString {
    name.to_str().map(allowed).map_or(name, OsString::from)
}

fn allowed(name: &str) -> String {
    let is_odd = |letter: char| letter.is_control() || r#"<>:"/\|?*"#.contains(letter);
    let name = name.replace(is_odd, "_");
    let end = name.trim_end_matches(['.', ' ']).len();
    let (kept, dots) = name.split_at(end);
    let before = if is_device(kept) { "_" } else { "" };
    format!("{before}{kept}{}", "_".repeat(dots.len()))
}

fn is_device(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or_default().trim_end().to_lowercase();
    let port = stem.strip_prefix("com").or_else(|| stem.strip_prefix("lpt"));
    let is_port = port.is_some_and(|port| matches!(port.as_bytes(), [b'1'..=b'9']));
    is_port || DEVICES.contains(&stem.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_that_every_system_allows_stay_as_they_are() {
        for name in
            ["a.jpg", "Caf\u{e9} (1).jpg", ".hidden.jpg", "com.jpg", "com10.jpg", "icon.jpg"]
        {
            assert_eq!(allowed(name), name);
        }
    }

    #[test]
    fn what_windows_refuses_or_reads_otherwise_is_replaced() {
        let made =
            ["a:b?.jpg", "a\nb.jpg", "a. ", "NUL.jpg", "con .x.jpg", "Lpt9.jpg"].map(allowed);
        assert_eq!(made, ["a_b_.jpg", "a_b.jpg", "a__", "_NUL.jpg", "_con .x.jpg", "_Lpt9.jpg"]);
    }
}
