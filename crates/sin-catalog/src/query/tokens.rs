//! Cuts what is typed in the search box into words and brackets.

/// One piece of what is typed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Token {
    Word(String),
    Or,
    /// An opening bracket, and whether what it holds is left out.
    Open(bool),
    Close,
}

/// Reads the text letter by letter.
#[derive(Default)]
struct Cutter {
    found: Vec<Token>,
    current: String,
    quoted: bool,
    /// Whether the piece being read had quotes, so is a word whatever it
    /// says.
    was_quoted: bool,
}

pub(super) fn tokens(text: &str) -> Vec<Token> {
    let mut cutter = Cutter::default();
    text.chars().for_each(|character| cutter.take(character));
    cutter.cut();
    cutter.found
}

impl Cutter {
    fn take(&mut self, character: char) {
        match character {
            '"' => self.quote(),
            c if self.quoted => self.current.push(c),
            '(' if self.is_at_start() => self.open(),
            ')' if !self.current.contains('(') => self.close(),
            c if c.is_whitespace() => self.cut(),
            c => self.current.push(c),
        }
    }

    const fn quote(&mut self) {
        self.quoted = !self.quoted;
        self.was_quoted = true;
    }

    /// Whether nothing is read yet of the next piece, but for a minus.
    fn is_at_start(&self) -> bool {
        matches!(self.current.as_str(), "" | "-") && !self.was_quoted
    }

    fn open(&mut self) {
        let negated = !std::mem::take(&mut self.current).is_empty();
        self.found.push(Token::Open(negated));
    }

    fn close(&mut self) {
        self.cut();
        self.found.push(Token::Close);
    }

    /// Ends the piece being read.
    fn cut(&mut self) {
        let word = std::mem::take(&mut self.current);
        let quoted = std::mem::take(&mut self.was_quoted);
        if !quoted && matches!(word.as_str(), "OR" | "|") {
            self.found.push(Token::Or);
        } else if !word.is_empty() {
            self.found.push(Token::Word(word));
        }
    }
}
