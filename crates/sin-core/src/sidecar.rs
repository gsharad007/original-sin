const SUPPLEMENTAL: &str = "supplemental-metadata";
/// Where Google cuts a sidecar's name, before `.json` and any number, in
/// UTF-16 units.
const CUT: usize = 46;

/// Whether the JSON file named `json` is the Takeout sidecar of the media
/// file named `media`, however Google shortened, numbered or marked it
/// edited.
#[must_use]
pub fn is_sidecar_for(media: &str, json: &str) -> bool {
    sidecar_names(media).any(|name| name == json)
}

/// Every name the Takeout sidecar of the media file named `media` may have,
/// the likeliest first.
pub fn sidecar_names(media: &str) -> impl Iterator<Item = String> + use<'_> {
    bases(media).flat_map(|(base, number)| {
        stems(&base).into_iter().map(move |stem| format!("{stem}{number}.json"))
    })
}

/// The media file's name, without the marks a sidecar's may lack, and the
/// number that goes after the sidecar's instead.
fn bases(media: &str) -> impl Iterator<Item = (String, &str)> {
    let bases = [
        Some((media.to_owned(), "")),
        without_edited(media).map(|base| (base, "")),
        renumbered(media),
        renumbered(media).and_then(|(base, number)| Some((without_edited(&base)?, number))),
    ];
    bases.into_iter().flatten()
}

/// What a sidecar's name may be before its number: the media file's name,
/// alone or with some of [`SUPPLEMENTAL`] after it. A name cut for its
/// length may end anywhere, even within the media file's own.
fn stems(base: &str) -> Vec<String> {
    let full = format!("{base}.{SUPPLEMENTAL}");
    let ends = full.char_indices().map(|(at, _)| at).chain([full.len()]).rev();
    let cut = ends.filter_map(|end| full.get(..end)).filter(|stem| {
        let reaches_the_tail = stem.len() > base.len() + 1;
        reaches_the_tail || (*stem != base && stem.encode_utf16().count() >= CUT)
    });
    std::iter::once(base).chain(cut).map(str::to_owned).collect()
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
