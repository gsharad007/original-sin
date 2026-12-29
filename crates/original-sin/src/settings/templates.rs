//! The saved details, one template a line: its name, creator, copyright,
//! caption and keywords, apart by tabs.

use crate::app::library::rights::Template;

pub(super) fn read(text: &str) -> Vec<Template> {
    text.lines().filter_map(template).collect()
}

/// The last two were not always kept.
fn template(line: &str) -> Option<Template> {
    let mut fields = line.split('\t').map(str::to_owned);
    let (name, creator, copyright) = (fields.next()?, fields.next()?, fields.next()?);
    let (caption, keywords) = (fields.next(), fields.next());
    let (caption, keywords) = (caption.unwrap_or_default(), keywords.unwrap_or_default());
    Some(Template { name, creator, copyright, caption, keywords })
}

pub(super) fn text(templates: &[Template]) -> String {
    let line = |t: &Template| {
        let fields = [&t.name, &t.creator, &t.copyright, &t.caption, &t.keywords];
        fields.map(|text| text.replace(['\t', '\n', '\r'], " ")).join("\t") + "\n"
    };
    templates.iter().map(line).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_survive_a_round_trip_and_older_ones_are_read() {
        let work = Template {
            name: "Work".into(),
            creator: "Ann\tLee".into(),
            caption: "{people} in {place}".into(),
            keywords: "work, =c=".into(),
            ..Template::default()
        };
        let kept = Template { creator: "Ann Lee".into(), ..work.clone() };
        assert_eq!(read(&text(&[work, Template::default()])), [kept, Template::default()]);
        let older =
            Template { name: "Mine".into(), copyright: "\u{a9} Ann".into(), ..Template::default() };
        assert_eq!(read("Mine\t\t\u{a9} Ann\nno tabs\n"), [older]);
    }
}
