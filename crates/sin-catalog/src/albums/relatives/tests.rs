//! Families of a few people.

use super::*;

fn typed(born: &str, parents: &str, partners: &str, children: &str) -> Relatives {
    let [born, parents, partners, children] =
        [born, parents, partners, children].map(str::to_owned);
    Relatives { born, parents, partners, children }
}

/// Ada and Bo have Cy and Di; Cy and Eve have Flo and Gus; Di has Hal.
fn family() -> Albums {
    let mut albums = Albums::default();
    albums.relate("Ada", &typed("1950", "", "Bo", "Cy, Di"));
    albums.relate("Bo", &typed("", "", "Ada", "Cy, Di"));
    albums.relate("Cy", &typed("1980-06-14", "Ada, Bo", "Eve", "Flo, Gus"));
    albums.relate("Hal", &typed("", "Di", "", ""));
    albums
}

fn found(albums: &Albums, relation: &str, word: &str) -> Vec<String> {
    let relation = Relation::named(relation).expect("a relation");
    albums.relatives_of(relation, word).into_iter().collect()
}

#[test]
fn each_kind_of_relative_follows_from_parents_and_partners() {
    let albums = family();
    for (relation, of, who) in [
        ("parents", "cy", "Ada, Bo"),
        ("children", "eve", ""),
        ("children", "cy", "Flo, Gus"),
        ("partner", "eve", "Cy"),
        ("siblings", "di", "Cy"),
        ("grandparents", "hal", "Ada, Bo"),
        ("grandchildren", "ada", "Flo, Gus, Hal"),
        ("aunts", "flo", "Di"),
        ("nephews", "di", "Flo, Gus"),
        ("cousins", "hal", "Flo, Gus"),
        ("family", "hal", "Ada, Bo, Cy, Di, Flo, Gus, Hal"),
        ("family", "zoe", ""),
    ] {
        assert_eq!(found(&albums, relation, of).join(", "), who, "{relation} of {of}");
    }
    assert_eq!(Relation::named("friends"), None);
    let follows = albums.follows("Flo");
    let said = [("Brothers and sisters", "Gus".to_owned()), ("Grandparents", "Ada, Bo".to_owned())];
    assert_eq!(follows, said);
}

#[test]
fn what_is_said_of_one_is_known_of_the_others_until_it_is_taken_back() {
    let mut albums = family();
    assert_eq!(albums.relatives("Eve"), typed("", "", "Cy", ""));
    assert_eq!(albums.relatives("Gus"), typed("", "Cy", "", ""));
    albums.relate("Cy", &typed("June 1980", "Ada, Cy", "", "Gus"));
    assert_eq!(albums.relatives("Cy"), typed("1980-06", "Ada", "", "Gus"));
    assert_eq!(albums.relatives("Eve"), Relatives::default());
    assert_eq!(albums.relatives("Bo").children, "Di");
    for name in ["Ada", "Bo", "Cy", "Di", "Hal"] {
        albums.relate(name, &Relatives::default());
    }
    assert_eq!(albums, Albums::default(), "nothing is kept for nothing");
}

#[test]
fn someone_renamed_stays_who_they_are_and_two_copies_join() {
    let mut albums = family();
    albums.rename_person("Cy", "Cyrus");
    assert_eq!(albums.relatives("Cyrus"), typed("1980-06-14", "Ada, Bo", "Eve", "Flo, Gus"));
    assert_eq!(albums.relatives("Cy"), Relatives::default());
    let mut other = Albums::default();
    other.relate("Ada", &typed("1951", "Ida", "", ""));
    albums.merge(other);
    assert_eq!(albums.relatives("Ada"), typed("1950", "Ida", "Bo", "Cyrus, Di"));
    let kept = Albums::read(&albums.to_json());
    assert_eq!(kept.as_ref(), Some(&albums));
}

#[test]
fn ages_are_told_as_closely_as_both_days_are_known() {
    let albums = family();
    let age = |name, day| albums.age(name, said(day).and_then(When::days).expect("days"));
    for (day, old) in [
        ("1981-02-14", Some("8 months")),
        ("1981-02-13", Some("7 months")),
        ("1987-06-13", Some("6")),
        ("1987-06-14", Some("7")),
        ("July 1987", Some("7")),
        ("1987", Some("about 7")),
        ("1980s", Some("about 4")),
        ("1980-06-13", None),
        ("1979", None),
    ] {
        assert_eq!(age("Cy", day).as_deref(), old, "{day}");
    }
    assert_eq!(age("Ada", "1987-01-01").as_deref(), Some("about 36"));
    assert_eq!(age("Bo", "1987-01-01"), None);
}
