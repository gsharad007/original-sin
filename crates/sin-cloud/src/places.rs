//! Town names for coordinates, from the free `GeoNames` dumps (CC BY 4.0).
//! Downloaded once into the cache; afterwards naming places is offline.

use std::fs;
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use sin_catalog::places::{Gazetteer, parse_countries, parse_towns};

use crate::http::{Failure, Request, Transport};

/// Where the `GeoNames` towns of 5000 people or more are downloaded from.
pub const TOWNS: &str = "https://download.geonames.org/export/dump/cities5000.zip";
/// Where the `GeoNames` country names are downloaded from.
pub const COUNTRIES: &str = "https://download.geonames.org/export/dump/countryInfo.txt";
/// The credit the place names need wherever they are shown.
pub const ATTRIBUTION: &str = "Place names \u{a9} GeoNames (CC BY 4.0)";

/// Where the gazetteer is kept within `cache`.
#[must_use]
pub fn places_file(cache: &Path) -> PathBuf {
    cache.join("places.tsv")
}

/// The gazetteer saved by an earlier download, if any.
#[must_use]
pub fn load(cache: &Path) -> Option<Gazetteer> {
    let text = fs::read_to_string(places_file(cache)).ok()?;
    Some(Gazetteer::from_text(&text)).filter(|g| !g.is_empty())
}

/// Downloads the towns and countries, saves a compact copy, returns it.
///
/// # Errors
///
/// Fails when the download fails or the copy cannot be saved.
pub fn download(transport: &dyn Transport, cache: &Path) -> Result<Gazetteer, Failure> {
    let countries =
        String::from_utf8_lossy(&transport.fetch(&Request::get(COUNTRIES))?).into_owned();
    let towns = first_text_in_zip(&transport.fetch(&Request::get(TOWNS))?)?;
    let gazetteer = Gazetteer::new(parse_towns(&towns, &parse_countries(&countries)));
    if gazetteer.is_empty() {
        return Err(Failure::Format("the town list was empty".into()));
    }
    fs::create_dir_all(cache)?;
    let partial = cache.join("places.tsv.partial");
    fs::write(&partial, gazetteer.to_text())?;
    fs::rename(&partial, places_file(cache))?;
    Ok(gazetteer)
}

fn first_text_in_zip(bytes: &[u8]) -> Result<String, Failure> {
    let broken = |e: zip::result::ZipError| Failure::Format(e.to_string());
    let mut archive = zip::ZipArchive::new(Cursor::new(bytes)).map_err(broken)?;
    let index = (0..archive.len())
        .find(|&i| {
            archive.name_for_index(i).is_some_and(|name| name.is_ok_and(|n| n.ends_with(".txt")))
        })
        .ok_or_else(|| Failure::Format("no town list in the download".into()))?;
    let mut text = String::new();
    archive.by_index(index).map_err(broken)?.read_to_string(&mut text)?;
    Ok(text)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;
    use crate::testing::Script;

    fn zip_of(name: &str, text: &str) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default()
            .compression_method(zip::CompressionMethod::Deflated);
        writer.start_file(name, options).expect("start");
        writer.write_all(text.as_bytes()).expect("write");
        writer.finish().expect("finish").into_inner()
    }

    const TOWN: &str = "1\tParis\tParis\t\t48.85\t2.35\tP\tPPLC\tFR\n";

    #[test]
    fn places_download_once_then_load_offline() {
        let cache = tempfile::tempdir().expect("temp");
        assert!(load(cache.path()).is_none());
        let script = Script::new(&[("countryInfo", "#c\nFR\tFRA\t250\tFR\tFrance\n")])
            .with_bytes("cities", zip_of("cities5000.txt", TOWN));
        let gazetteer = download(&script, cache.path()).expect("download");
        assert_eq!(gazetteer.len(), 1);
        let loaded = load(cache.path()).expect("saved");
        let name = loaded.name_of(sin_core::Place::try_new(48.86, 2.34, None).expect("place"));
        assert_eq!(name.map(|n| n.country.clone()), Some("France".to_owned()));
    }

    #[test]
    fn broken_downloads_are_refused() {
        let cache = tempfile::tempdir().expect("temp");
        let not_zip = Script::new(&[("countryInfo", ""), ("cities", "plain text")]);
        assert!(matches!(download(&not_zip, cache.path()), Err(Failure::Format(_))));
        let no_text =
            Script::new(&[("countryInfo", "")]).with_bytes("cities", zip_of("readme.md", TOWN));
        assert!(matches!(download(&no_text, cache.path()), Err(Failure::Format(_))));
        let empty =
            Script::new(&[("countryInfo", "")]).with_bytes("cities", zip_of("cities.txt", ""));
        assert!(matches!(download(&empty, cache.path()), Err(Failure::Format(_))));
    }
}
