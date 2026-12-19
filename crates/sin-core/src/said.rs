/// What a photo says of itself: the stars, tags, caption, people and
/// credits another program wrote into the file, such as Lightroom,
/// Windows Photos or Picasa.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Said {
    /// Stars, from 1 to 5; none at 0.
    pub stars: u8,
    /// Whether the photo is marked rejected.
    pub rejected: bool,
    /// The colour label's name, as the file gives it.
    pub label: Option<String>,
    /// Keywords, nested ones joined with `/`.
    pub tags: Vec<String>,
    /// The caption.
    pub caption: Option<String>,
    /// Each person named, with their face's area when the file gives one:
    /// its centre and size in ten-thousandths of the picture.
    pub people: Vec<Person>,
    /// Who made the photo.
    pub creator: Option<String>,
    /// Who owns its copyright.
    pub copyright: Option<String>,
    /// Lightroom's or Camera Raw's edits, each setting by its name with its
    /// value as written.
    pub edits: Vec<(String, String)>,
}

/// A person a photo names, and where their face is, if it says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Person {
    /// The person's name.
    pub name: String,
    /// Their face's centre across and down, width and height, in
    /// ten-thousandths of the picture.
    pub area: Option<[u16; 4]>,
}

impl Said {
    /// Whether the photo says nothing this app keeps.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Fills in what this left unsaid from `other`, which another part of
    /// the file said, and adds its tags and people not already here.
    pub fn fill(&mut self, other: Self) {
        if self.stars == 0 {
            self.stars = other.stars;
        }
        self.rejected |= other.rejected;
        fill(&mut self.label, other.label);
        fill(&mut self.caption, other.caption);
        fill(&mut self.creator, other.creator);
        fill(&mut self.copyright, other.copyright);
        if self.edits.is_empty() {
            self.edits = other.edits;
        }
        add(&mut self.tags, other.tags, |kept, tag| kept.eq_ignore_ascii_case(tag));
        add(&mut self.people, other.people, |kept, person| {
            kept.name.eq_ignore_ascii_case(&person.name)
        });
    }
}

/// Adds each of `more` that is not the `same` as one already kept.
fn add<T>(kept: &mut Vec<T>, more: Vec<T>, same: impl Fn(&T, &T) -> bool) {
    for one in more {
        if !kept.iter().any(|k| same(k, &one)) {
            kept.push(one);
        }
    }
}

fn fill(slot: &mut Option<String>, other: Option<String>) {
    if slot.is_none() {
        *slot = other;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(stars: u8, tags: &[&str], caption: Option<&str>) -> Said {
        Said {
            stars,
            tags: tags.iter().map(|&tag| tag.to_owned()).collect(),
            caption: caption.map(str::to_owned),
            ..Said::default()
        }
    }

    #[test]
    fn what_was_said_first_stands_and_the_rest_fills_the_gaps() {
        let mut first = said(4, &["Paris", "dog"], None);
        let person = |name: &str| Person { name: name.to_owned(), area: None };
        first.people.push(person("Ann"));
        let mut second = said(2, &["DOG", "beach"], Some("At the sea"));
        second.people.extend([person("ann"), person("Bob")]);
        second.rejected = true;
        first.fill(second);
        assert_eq!(first.stars, 4, "the first rating stands");
        assert_eq!(first.tags, ["Paris", "dog", "beach"], "tags once each, whatever their case");
        assert_eq!(first.caption.as_deref(), Some("At the sea"));
        let names: Vec<&str> = first.people.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Ann", "Bob"]);
        assert!(first.rejected);
        let mut unrated = Said::default();
        unrated.fill(said(3, &[], None));
        assert_eq!(unrated.stars, 3, "a rating fills an unrated photo");
    }

    #[test]
    fn a_photo_that_says_nothing_is_empty() {
        assert!(Said::default().is_empty());
        assert!(!said(1, &[], None).is_empty());
    }
}
