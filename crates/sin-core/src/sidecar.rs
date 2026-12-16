const SUPPLEMENTAL: &str = "supplemental-metadata";

/// Whether the JSON file named `json` is the Takeout sidecar of the media
/// file named `media`, however Google shortened, numbered or marked it
/// edited.
#[must_use]
pub fn is_sidecar_for(media: &str, json: &str) -> bool {
    json.strip_suffix(".json").is_some_and(|stem| {
        [
            Some((media.to_owned(), "")),
            without_edited(media).map(|base| (base, "")),
            renumbered(media),
        ]
        .into_iter()
        .flatten()
        .any(|(base, number)| names_the_media(&base, number, stem))
    })
}

fn names_the_media(base: &str, number: &str, stem: &str) -> bool {
    stem.strip_suffix(number).is_some_and(|stem| {
        stem == base
            || stem
                .strip_prefix(base)
                .and_then(|rest| rest.strip_prefix('.'))
                .is_some_and(|tail| !tail.is_empty() && SUPPLEMENTAL.starts_with(tail))
    })
}

fn without_edited(media: &str) -> Option<String> {
    let (stem, extension) = media.rsplit_once('.')?;
    Some(format!("{}.{extension}", stem.strip_suffix("-edited")?))
}

fn renumbered(media: &str) -> Option<(String, &str)> {
    let (stem, extension) = media.rsplit_once('.')?;
    let open = stem.rfind('(')?;
    let (name, number) = stem.split_at(open);
    let digits = number.strip_prefix('(')?.strip_suffix(')')?;
    let is_number = !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit());
    is_number.then(|| (format!("{name}.{extension}"), number))
}
