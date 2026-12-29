//! The code that opens the library, and those who have given it.

use std::fmt;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::clock;

/// Letters and digits that are not mistaken for one another.
const LETTERS: &[u8; 32] = b"abcdefghjkmnpqrstuvwxyz23456789w";
const LENGTH: usize = 8;

/// How many wrong codes are heard out within [`WHILE`].
const TRIES: usize = 10;
const WHILE: Duration = Duration::from_secs(60);

/// What a device types to be let in. It is kept, so a device is let in
/// again until there is a new code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Code(String);

impl Code {
    /// A code no one can guess.
    ///
    /// # Errors
    ///
    /// Fails when the system has nothing random to give.
    pub fn random() -> Result<Self, String> {
        let mut bytes = [0u8; LENGTH];
        getrandom::fill(&mut bytes).map_err(|error| error.to_string())?;
        let letter = |byte: u8| LETTERS.get(usize::from(byte % 32)).copied().map(char::from);
        Ok(Self(bytes.into_iter().filter_map(letter).collect()))
    }

    /// The code as someone typed it, however they spaced it; none if it
    /// cannot be one.
    #[must_use]
    pub fn parse(typed: &str) -> Option<Self> {
        let kept = typed.chars().filter(char::is_ascii_alphanumeric);
        let code: String = kept.map(|letter| letter.to_ascii_lowercase()).collect();
        (code.len() == LENGTH).then_some(Self(code))
    }

    /// The code without its gap, as it is kept and put in a link.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// What a device that gave the code keeps to be let in by.
    fn pass(&self) -> String {
        blake3::derive_key("original-sin 2026 pass of the home web page", self.0.as_bytes())
            .iter()
            .fold(String::new(), |pass, byte| pass + &format!("{byte:02x}"))
    }
}

impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (first, last) = self.0.split_at_checked(LENGTH / 2).unwrap_or((&self.0, ""));
        write!(f, "{first} {last}")
    }
}

/// What giving a code came to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Knock {
    /// It is right: the pass to keep.
    Open(String),
    Wrong,
    /// Too many were wrong just now.
    Wait,
}

pub(crate) struct Door {
    code: Code,
    pass: String,
    /// When the latest wrong codes were given.
    wrong: Mutex<Vec<Instant>>,
}

impl Door {
    pub(crate) fn new(code: Code) -> Self {
        Self { pass: code.pass(), code, wrong: Mutex::new(Vec::new()) }
    }

    /// Whether this pass lets a device in.
    pub(crate) fn lets(&self, pass: Option<&str>) -> bool {
        pass.is_some_and(|pass| same(pass, &self.pass))
    }

    pub(crate) fn knock(&self, typed: &str) -> Knock {
        self.knock_at(typed, clock::instant())
    }

    fn knock_at(&self, typed: &str, now: Instant) -> Knock {
        let mut wrong = self.wrong.lock().unwrap_or_else(PoisonError::into_inner);
        wrong.retain(|at| now.saturating_duration_since(*at) < WHILE);
        let knock = if wrong.len() < TRIES { self.hear(typed) } else { Knock::Wait };
        wrong.extend((knock == Knock::Wrong).then_some(now));
        knock
    }

    fn hear(&self, typed: &str) -> Knock {
        let right = Code::parse(typed).is_some_and(|code| same(&code.0, &self.code.0));
        if right { Knock::Open(self.pass.clone()) } else { Knock::Wrong }
    }
}

/// Whether two texts are the same, taking as long wherever they differ.
fn same(one: &str, other: &str) -> bool {
    let differing = one.bytes().zip(other.bytes()).fold(0, |all, (a, b)| all | (a ^ b));
    one.len() == other.len() && differing == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn door() -> Door {
        Door::new(Code::parse("abcd efgh").expect("a code"))
    }

    #[test]
    fn a_code_is_read_however_it_is_typed_and_none_is_like_another() {
        let code = Code::random().expect("a code");
        assert_eq!(Code::parse(&code.to_string().to_uppercase()), Some(code.clone()));
        assert_ne!(Code::random().expect("a code"), code);
        assert_eq!(Code::parse("abcd-EFGH").expect("a code").to_string(), "abcd efgh");
        for typed in ["", "abcdefg", "abcdefghi", "\u{e9}bcdefgh"] {
            assert_eq!(Code::parse(typed), None, "{typed}");
        }
    }

    #[test]
    fn the_right_code_gives_a_pass_that_lets_in() {
        let Knock::Open(pass) = door().knock("ABCD EFGH") else { panic!("let in") };
        assert!(door().lets(Some(&pass)), "the same code lets in after a restart");
        assert!(!pass.contains("abcd"), "the pass does not tell the code");
        assert!(!door().lets(None) && !door().lets(Some("")) && !door().lets(Some("pass")));
        let other = Door::new(Code::parse("abcdefgj").expect("a code"));
        assert!(!other.lets(Some(&pass)), "a new code shuts everyone out");
    }

    #[test]
    fn after_many_wrong_codes_none_is_heard_for_a_while() {
        let (door, now) = (door(), clock::instant());
        let wrong = (0..TRIES).map(|_| door.knock_at("wrongone", now));
        assert!(wrong.into_iter().all(|knock| knock == Knock::Wrong));
        assert_eq!(door.knock_at("abcdefgh", now), Knock::Wait);
        assert_eq!(door.knock_at("abcdefgh", now + WHILE / 2), Knock::Wait);
        assert!(matches!(door.knock_at("abcdefgh", now + WHILE), Knock::Open(_)));
    }
}
