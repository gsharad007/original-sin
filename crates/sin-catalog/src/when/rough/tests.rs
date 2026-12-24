use super::*;

#[test]
fn dates_known_only_roughly_are_understood_as_people_say_them() {
    let said = [
        ("1987", "1987"),
        ("June 1987", "June 1987"),
        ("sept. 1987", "September 1987"),
        ("1987-06", "June 1987"),
        ("Summer 1987", "June \u{2013} August 1987"),
        ("winter 1987", "December 1987 \u{2013} February 1988"),
        ("about 1987", "About 1987"),
        ("c. 1987", "About 1987"),
        ("1987?", "About 1987"),
        ("the 1980s", "1980s"),
        ("1980's", "1980s"),
        ("198x", "1980s"),
        ("1983-1987", "1983 \u{2013} 1987"),
        ("1983 to 1987", "1983 \u{2013} 1987"),
        ("may 1987 - june 1987", "May \u{2013} June 1987"),
        ("14 June 1987", "1987-06-14 00:00:00"),
        ("June 14th, 1987", "1987-06-14 00:00:00"),
        ("1987-06-14..1987-07-03", "14 June \u{2013} 3 July 1987"),
    ];
    for (typed, shown) in said {
        assert_eq!(parse(typed).map(|when| when.to_string()).as_deref(), Some(shown), "{typed}");
    }
    for odd in ["", "yesterday", "ju 1987", "1987-13", "1987-1983", "0100", "87", "s"] {
        assert_eq!(parse(odd), None, "{odd}");
    }
}
