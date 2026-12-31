//! A large catalog in memory searched, sorted, counted and compared.

use sin_catalog::{Collection, Edit, Query, Rating, Sort, SortKey};
use sin_core::Facts;

use super::samples::catalog;
use super::{Bench, Done};

const PHOTOS: u64 = 100_000;
const TASKS: [&str; 6] = ["select", "search", "count", "look-alikes", "rate", "judge"];

pub(super) fn run(bench: &Bench) -> Done {
    if !bench.wants_any(&TASKS) {
        return Ok(());
    }
    let mut photos = catalog(PHOTOS);
    let all = Collection::All;
    for (name, key) in
        [("date", SortKey::Date), ("name", SortKey::Name), ("folder", SortKey::Folder)]
    {
        let sort = Sort { key, descending: true };
        bench.time(&format!("select all by {name}"), || {
            photos.select(&all, &Query::default(), sort)
        })?;
    }
    for words in ["b", "beach", "2019 garden", "img_0123", "camera:pixel"] {
        bench.time(&format!("search for {words}"), || {
            photos.select(&all, &Query::parse(words), Sort::default())
        })?;
    }
    bench.time("count for the sidebar", || catalog_counted(&photos))?;
    bench.time("look-alikes", || catalog(PHOTOS / 4).copies().groups.len())?;
    let every: Vec<usize> = (0..photos.len()).collect();
    let mut stars = [Rating::default(), Rating::new(4).unwrap_or_default()].into_iter().cycle();
    bench.time("rate all", || {
        stars.next().map(|rating| photos.apply(&every, &Edit::Rate(rating)).len())
    })?;
    judged(bench)
}

fn catalog_counted(photos: &sin_catalog::Catalog) -> sin_catalog::Overview {
    photos.overview()
}

fn judged(bench: &Bench) -> Done {
    if !bench.wants("judge") {
        return Ok(());
    }
    let facts = |count| -> Vec<Facts> {
        catalog(count).files().map(|entry| (*entry.facts).clone()).collect()
    };
    let (library, sent) = (facts(30_000), facts(10_000));
    let changed: Vec<Facts> = sent
        .into_iter()
        .enumerate()
        .map(|(at, mut photo)| {
            if at % 3 == 0 {
                photo.content = sin_core::ContentHash::from_bytes(
                    [at.to_le_bytes(); 4].concat().try_into().unwrap_or_default(),
                );
            }
            photo
        })
        .collect();
    bench.time("judge a takeout", || sin_core::judge(&library, &changed))
}
