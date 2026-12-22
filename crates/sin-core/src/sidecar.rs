const SUPPLEMENTAL: &str = "supplemental-metadata";
/// Where Google cuts a sidecar's name, before `.json` and any number, in
/// UTF-16 units.
const CUT: usize = 46;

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
            renumbered(media).and_then(|(base, number)| Some((without_edited(&base)?, number))),
        ]
        .into_iter()
        .flatten()
        .any(|(base, number)| names_the_media(&base, number, stem))
    })
}

/// Whether `stem`, without its number, is the media file's name, alone or
/// with some of [`SUPPLEMENTAL`] after it. A name cut for its length may
/// end anywhere, even within the media file's own.
fn names_the_media(base: &str, number: &str, stem: &str) -> bool {
    stem.strip_suffix(number).is_some_and(|stem| {
        let reaches_the_tail = stem.len() > base.len() + 1;
        let is_cut = stem.encode_utf16().count() >= CUT;
        stem == base
            || ((reaches_the_tail || is_cut) && format!("{base}.{SUPPLEMENTAL}").starts_with(stem))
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
