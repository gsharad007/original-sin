//! Reading the email addresses an album is to be shared with.

use std::collections::BTreeSet;

use super::Asking;

impl Asking {
    /// Why the album cannot be shared with those written, if it cannot:
    /// none is written, or some of it is not an address.
    #[must_use]
    pub fn problem(&self) -> Option<String> {
        let mut odd = words(&self.people).filter(|word| !is_address(word)).peekable();
        if odd.peek().is_some() {
            let odd: Vec<&str> = odd.collect();
            return Some(format!("Not an email address: {}", odd.join(", ")));
        }
        let none = words(&self.people).next().is_none();
        none.then(|| "Write the email address of at least one person.".to_owned())
    }
}

/// The addresses in a text.
pub(crate) fn addresses(text: &str) -> BTreeSet<String> {
    words(text).filter(|word| is_address(word)).map(str::to_lowercase).collect()
}

/// What is written between commas, semicolons, spaces and lines; of a name
/// with its address in angle brackets, as mail programs copy them, only
/// the address.
fn words(text: &str) -> impl Iterator<Item = &str> {
    let parts = text.split([',', ';', '\n']).flat_map(|part| {
        let address = part.split_once('<').and_then(|(_, rest)| rest.split_once('>'));
        address.map_or(part, |(address, _)| address).split_whitespace()
    });
    parts.filter(|word| !word.is_empty())
}

/// Whether it reads as someone at a site, as in `ann@example.com`.
fn is_address(word: &str) -> bool {
    let Some((who, site)) = word.split_once('@') else { return false };
    let is_site =
        site.contains('.') && !site.contains('@') && site.split('.').all(|p| !p.is_empty());
    !who.is_empty() && is_site
}

#[cfg(test)]
mod tests {
    use super::*;

    fn problem(people: &str) -> Option<String> {
        Asking { people: people.into(), ..Asking::default() }.problem()
    }

    #[test]
    fn what_is_not_an_address_is_named() {
        assert_eq!(problem("ann@example.com; Bob@Example.co.uk"), None);
        assert_eq!(
            problem("ann@example.com, bob.example.com cy@site @x.y a@b@c.d e@.f").as_deref(),
            Some("Not an email address: bob.example.com, cy@site, @x.y, a@b@c.d, e@.f")
        );
        assert!(problem(" ,\n").is_some_and(|why| why.contains("at least one")));
    }

    #[test]
    fn names_copied_with_their_addresses_are_passed_over() {
        let copied = "Ann Lee <Ann@Example.com>, \"Bob\" <bob@example.com>";
        assert_eq!(problem(copied), None);
        let both = ["ann@example.com", "bob@example.com"].map(str::to_owned);
        assert_eq!(addresses(copied), BTreeSet::from(both));
    }
}
