//! Finding anything by typing: every action, album, person, place, tag and
//! date in one list, so nothing has to be looked for in a menu.

use super::{App, Cmd};

/// The list as it stands: what was typed, and which line is picked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Palette {
    pub query: String,
    pub at: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Msg {
    Open,
    Close,
    Type(String),
    /// Picks the line this far down.
    Pick(usize),
}

impl App {
    /// The finder and the sheet of keys, which lie over the window.
    pub(super) fn over(&mut self, msg: super::Msg) -> Vec<Cmd> {
        match msg {
            super::Msg::Palette(msg) => self.find(msg),
            super::Msg::Keys(shown) => (self.keys, self.changing) = (shown, None),
            super::Msg::Keymap(msg) => return self.rekey(msg),
            _ => {}
        }
        Vec::new()
    }
}

impl App {
    /// There is nothing to find without a library, and the finder and the
    /// sheet of keys take each other's place.
    fn find(&mut self, msg: Msg) {
        let opens = msg == Msg::Open;
        if !opens || self.library.is_open() {
            self.keys &= !opens;
            self.palette = answered(self.palette.take(), msg);
        }
    }
}

/// The list after `msg`; `None` when it is closed.
#[must_use]
pub(crate) fn answered(palette: Option<Palette>, msg: Msg) -> Option<Palette> {
    match msg {
        Msg::Open => Some(Palette::default()),
        Msg::Close => None,
        Msg::Type(query) => palette.map(|_| Palette { query, at: 0 }),
        Msg::Pick(at) => palette.map(|open| Palette { at, ..open }),
    }
}

/// How well `name` answers `query`: lower is better, `None` is not at all.
/// Every word typed must start a word of the name or lie within it.
#[must_use]
pub(crate) fn rank(name: &str, query: &str) -> Option<usize> {
    let (name, query) = (name.to_lowercase(), query.trim().to_lowercase());
    let parts: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).collect();
    let starts = |word: &str| parts.iter().any(|part| part.starts_with(word));
    let words = || query.split_whitespace();
    let answers =
        [name.starts_with(&query), words().all(starts), words().all(|word| name.contains(word))];
    answers.iter().position(|&answers| answers)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_opens_empty_and_typing_picks_the_first_line_again() {
        assert_eq!(answered(None, Msg::Type("a".into())), None, "closed");
        let open = answered(None, Msg::Open);
        let moved = answered(open, Msg::Pick(3));
        assert_eq!(moved.as_ref().map(|p| p.at), Some(3));
        let typed = answered(moved, Msg::Type("ex".into()));
        assert_eq!(typed, Some(Palette { query: "ex".into(), at: 0 }));
        assert_eq!(answered(typed, Msg::Close), None);
    }

    #[test]
    fn names_that_start_with_what_was_typed_come_first() {
        assert_eq!(rank("Export copies", "exp"), Some(0));
        assert_eq!(rank("Make a collage", "coll"), Some(1));
        assert_eq!(rank("Make a collage", "coll make"), Some(1));
        assert_eq!(rank("Make a collage", "llage"), Some(2));
        assert_eq!(rank("Make a collage", "print"), None);
        assert_eq!(rank("Anything", ""), Some(0));
    }
}
