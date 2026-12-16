//! The newest published version, from the project's GitHub releases. It
//! only tells: nothing is downloaded or installed.

use crate::http::{Failure, Request, Transport};

/// A published version and the page to download it from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    /// The version number, without the leading `v`, such as `0.2.0`.
    pub version: String,
    /// The release's page on GitHub.
    pub page: String,
}

/// Asks GitHub for the newest release of `repo` (`owner/name`).
///
/// Pre-releases and drafts are not counted, as GitHub leaves them out. The
/// page is built from the tag rather than taken from the answer, so only a
/// page of this project's releases can be opened.
///
/// # Errors
///
/// Fails when GitHub cannot be reached or its answer cannot be read.
pub fn latest(transport: &dyn Transport, repo: &str) -> Result<Release, Failure> {
    let url = format!("https://api.github.com/repos/{repo}/releases/latest");
    let bytes = transport.fetch(&Request::get(url))?;
    let answer: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|error| Failure::Format(error.to_string()))?;
    let tag =
        answer.get("tag_name").and_then(serde_json::Value::as_str).filter(|tag| safe_tag(tag));
    let tag = tag.ok_or_else(|| Failure::Format("the release has no usable tag".into()))?;
    let version = tag.strip_prefix('v').unwrap_or(tag).to_owned();
    Ok(Release { version, page: format!("https://github.com/{repo}/releases/tag/{tag}") })
}

/// Whether `candidate` is a later version than `current`, comparing the
/// dotted numbers in turn. Anything that is not plain numbers is never
/// newer.
#[must_use]
pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (numbers(candidate), numbers(current)) {
        (Some(candidate), Some(current)) => candidate > current,
        _ => false,
    }
}

/// `1.2.3` as `[1, 2, 3]`, with missing parts as 0.
fn numbers(version: &str) -> Option<[u64; 3]> {
    let mut parts = [0; 3];
    let mut pieces = version.split('.');
    for part in &mut parts {
        if let Some(piece) = pieces.next() {
            *part = piece.parse().ok()?;
        }
    }
    pieces.next().is_none().then_some(parts)
}

/// A tag fit to put in a URL: letters, digits, dots, dashes and underscores.
fn safe_tag(tag: &str) -> bool {
    !tag.is_empty()
        && tag.len() <= 64
        && tag.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Script;

    #[test]
    fn the_newest_release_is_read_from_github() {
        let web = Script::new(&[("releases/latest", r#"{"tag_name":"v0.2.0","draft":false}"#)]);
        let release = latest(&web, "someone/app").expect("release");
        assert_eq!(release.version, "0.2.0");
        assert_eq!(release.page, "https://github.com/someone/app/releases/tag/v0.2.0");
        let sent = web.sent();
        assert_eq!(sent[0].url, "https://api.github.com/repos/someone/app/releases/latest");
    }

    #[test]
    fn odd_answers_are_refused() {
        for body in [r#"{"tag_name":"v1/../../x"}"#, r#"{"tag_name":""}"#, "{}", "not json"] {
            let web = Script::new(&[("releases", body)]);
            assert!(matches!(latest(&web, "a/b"), Err(Failure::Format(_))), "{body}");
        }
        let web = Script::new(&[("releases", "!404")]);
        assert!(matches!(latest(&web, "a/b"), Err(Failure::Status(404, _))));
    }

    #[test]
    fn versions_compare_by_their_numbers() {
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("1", "0.9"));
        assert!(is_newer("0.1.1", "0.1"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.0.9", "0.1.0"));
        for odd in ["0.2.0-beta", "1.2.3.4", "x", ""] {
            assert!(!is_newer(odd, "0.1.0"), "{odd}");
        }
    }
}
