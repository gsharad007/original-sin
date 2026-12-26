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
/// the likeliest first: those that say its whole name before those that
/// cut it, which other files' may begin with too.
pub fn sidecar_names(media: &str) -> impl Iterator<Item = String> + use<'_> {
    let whole = bases(media).flat_map(|(base, number)| numbered(whole_stems(&base), number));
    let cut = bases(media).flat_map(|(base, number)| numbered(cut_stems(&base), number));
    whole.chain(cut)
}

fn numbered(stems: Vec<String>, number: &str) -> impl Iterator<Item = String> + use<'_> {
    stems.into_iter().map(move |stem| format!("{stem}{number}.json"))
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
/// alone or with some of [`SUPPLEMENTAL`] after it.
fn whole_stems(base: &str) -> Vec<String> {
    let tails = (1..=SUPPLEMENTAL.len()).rev().filter_map(|end| SUPPLEMENTAL.get(..end));
    std::iter::once(base.to_owned()).chain(tails.map(|tail| format!("{base}.{tail}"))).collect()
}

/// What is left of a name cut for its length, which may end anywhere, even
/// within the media file's own. One that lost its number is of the file
/// without one.
fn cut_stems(base: &str) -> Vec<String> {
    let number = number_start(base).unwrap_or(0);
    let full = format!("{base}.");
    let ends = full.char_indices().map(|(at, _)| at).chain([full.len()]);
    let ends = ends.filter(|&end| end > number).rev();
    let cut = ends.filter_map(|end| full.get(..end));
    let long = cut.filter(|stem| *stem != base && stem.encode_utf16().count() >= CUT);
    long.map(str::to_owned).collect()
}

/// Where the number that tells two files of one name apart starts.
fn number_start(base: &str) -> Option<usize> {
    let original = without_edited(base);
    let (_, number) = renumbered(original.as_deref().unwrap_or(base))?;
    base.rfind(number)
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The first of these names that is the sidecar's.
    fn first<'a>(media: &str, there: &[&'a str]) -> Option<&'a str> {
        sidecar_names(media).find_map(|name| there.iter().find(|json| **json == name).copied())
    }

    /// The sidecar's name when this one is cut after so many letters.
    fn cut(name: &str, letters: usize) -> String {
        format!("{}.json", name.chars().take(letters).collect::<String>())
    }

    #[test]
    fn a_number_tells_long_names_cut_alike_apart() {
        let shared = "0".repeat(47);
        let plain = cut(&shared, 46);
        let numbered = plain.replace(".json", "(1).json");
        let both = [plain.as_str(), numbered.as_str()];
        assert_eq!(first(&format!("{shared}.jpg"), &both), Some(both[0]));
        let second = format!("{shared}(1).jpg");
        assert_eq!(first(&second, &both), Some(both[1]));
        assert_eq!(first(&second, &both[..1]), None, "that is of the first");
        assert_eq!(first(&second, &[&cut(&shared, 47)]), None);
        let edited = format!("{shared}(1)-edited.jpg");
        assert_eq!(first(&edited, &both[..1]), None);
    }

    #[test]
    fn a_whole_name_goes_before_a_cut_one() {
        let long = format!("{}.jpg", "0".repeat(44));
        let (whole, short) = (format!("{long}.supp.json"), cut(&long, 46));
        assert_eq!(first(&long, &[&short, &whole]), Some(whole.as_str()));
        assert_eq!(first(&long, &[&short]), Some(short.as_str()));
        assert_eq!(first(&long, &[&cut(&long, 45)]), None);
    }

    #[test]
    fn a_name_of_its_own_with_a_number_may_be_cut_within_it() {
        let own = format!("{}(12).jpg", "0".repeat(44));
        assert!(is_sidecar_for(&own, &cut(&own, 46)));
        assert!(!is_sidecar_for(&own, &cut(&own, 44)));
    }
}
