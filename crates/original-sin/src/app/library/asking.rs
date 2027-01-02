//! Questions typed into the search in plain words: read as a search, and
//! answered from the photos it finds.

use sin_catalog::question::{self, Known};
use sin_catalog::{Query, Question};

use super::Library;

/// What the search box asks, and what the photos say to it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Asked {
    pub question: Question,
    /// The answer in words, unless the photos are the answer.
    pub answer: Option<String>,
}

impl From<Question> for Asked {
    fn from(question: Question) -> Self {
        Self { question, answer: None }
    }
}

impl Library {
    /// The search in force: what is asked for, or else what is typed.
    pub fn search_text(&self) -> &str {
        self.asked.as_ref().map_or(&self.query, |asked| &asked.question.search)
    }

    /// The photos that what is typed finds. Text that surely asks in plain
    /// words is read as a question, other text only if nothing has its
    /// words.
    pub(super) fn searched(&mut self) -> Vec<usize> {
        let question = self.read_question();
        let sure = question.clone().filter(|question| question.sure);
        let found = self.found_by(sure);
        let last = self.asked.is_some() || self.by_description || !found.is_empty();
        if last { found } else { self.loosely_found(question) }
    }

    /// The photos a loose reading finds, which is forgotten if none are.
    fn loosely_found(&mut self, question: Option<Question>) -> Vec<usize> {
        let found = self.found_by(question);
        self.asked = self.asked.take().filter(|_| !found.is_empty());
        found
    }

    pub(super) fn read_question(&self) -> Option<Question> {
        let known = Known {
            today: self.today,
            overview: &self.overview,
            albums: &self.catalog.albums,
            describing: self.by_description,
        };
        question::read(&self.query, &known)
    }

    /// The photos a question asks for, or those what is typed finds.
    fn found_by(&mut self, question: Option<Question>) -> Vec<usize> {
        self.asked = question.map(Asked::from);
        let query = Query::parse(self.search_text());
        match self.describing() {
            Some(words) => self.described(&query, &words),
            None => self.catalog.select(&self.collection, &query, self.sort),
        }
    }

    /// Works out the answer to the question from the photos shown.
    pub(super) fn answer_question(&mut self) {
        if let Some(asked) = &mut self.asked {
            asked.answer = asked.question.answer(&self.catalog, &self.shown);
        }
    }
}

#[cfg(test)]
mod tests;
