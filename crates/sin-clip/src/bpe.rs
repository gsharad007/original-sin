//! CLIP's tokenizer: text as the byte-pair pieces the model learnt.
//!
//! Text is lowercased and split into words, numbers and punctuation; each
//! piece's UTF-8 bytes are written as printable characters, and the
//! learnt merges join them into the longest pieces the vocabulary has.

use std::collections::HashMap;
use std::io::Read;

use flate2::read::GzDecoder;
use regex::Regex;

use crate::Error;

/// How many tokens the model reads, start and end included.
pub(crate) const CONTEXT: usize = 77;
/// The vocabulary: 256 bytes, the same ending a word, the merges, and
/// the start and end marks.
const MERGES: usize = 49152 - 256 - 2;

pub(crate) struct Bpe {
    ranks: HashMap<(String, String), usize>,
    ids: HashMap<String, u32>,
    bytes: [char; 256],
    split: Regex,
    start: u32,
    end: u32,
}

impl Bpe {
    /// From the gzipped merges file CLIP was published with.
    pub(crate) fn from_gzip(gzipped: &[u8]) -> Result<Self, Error> {
        let merges = merges(gzipped)?;
        let bytes = byte_chars();
        let ids: HashMap<String, u32> = bytes
            .iter()
            .map(char::to_string)
            .chain(bytes.iter().map(|c| format!("{c}</w>")))
            .chain(merges.iter().map(|(a, b)| format!("{a}{b}")))
            .chain(["<start_of_text>".to_owned(), "<end_of_text>".to_owned()])
            .zip(0..)
            .collect();
        let start = ids.get("<start_of_text>").copied().unwrap_or_default();
        let end = ids.get("<end_of_text>").copied().unwrap_or_default();
        let ranks = merges.into_iter().zip(0..).collect();
        let split = Regex::new(r"(?i)'s|'t|'re|'ve|'m|'ll|'d|\p{L}+|\p{N}|[^\s\p{L}\p{N}]+")
            .map_err(|e| Error(e.to_string()))?;
        Ok(Self { ranks, ids, bytes, split, start, end })
    }

    /// The tokens for `text`, between the start and end marks, cut to
    /// what the model reads.
    pub(crate) fn encode(&self, text: &str) -> Vec<u32> {
        let clean = text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
        let mut tokens = vec![self.start];
        for piece in self.split.find_iter(&clean) {
            let chars: String =
                piece.as_str().bytes().filter_map(|b| self.bytes.get(usize::from(b))).collect();
            tokens.extend(self.merge(&chars).iter().filter_map(|part| self.ids.get(part)));
        }
        tokens.truncate(CONTEXT - 1);
        tokens.push(self.end);
        tokens
    }

    /// Joins the piece's characters by the learnt merges, earliest first.
    fn merge(&self, piece: &str) -> Vec<String> {
        let mut word: Vec<String> = piece.chars().map(String::from).collect();
        if let Some(last) = word.last_mut() {
            last.push_str("</w>");
        }
        loop {
            let best = word
                .windows(2)
                .filter_map(|pair| pair.first().zip(pair.get(1)))
                .filter_map(|(first, second)| {
                    let pair = (first.clone(), second.clone());
                    self.ranks.get(&pair).map(|rank| (*rank, pair))
                })
                .min_by_key(|(rank, _)| *rank);
            let Some((_, pair)) = best else { return word };
            word = join_pair(word, &pair);
        }
    }
}

/// The learnt merges, in the order they were learnt.
fn merges(gzipped: &[u8]) -> Result<Vec<(String, String)>, Error> {
    let mut text = String::new();
    GzDecoder::new(gzipped)
        .read_to_string(&mut text)
        .map_err(|e| Error(format!("the vocabulary could not be read ({e})")))?;
    let merges: Vec<(String, String)> = text
        .lines()
        .skip(1)
        .take(MERGES)
        .filter_map(|line| line.split_once(' '))
        .map(|(a, b)| (a.to_owned(), b.to_owned()))
        .collect();
    if merges.len() == MERGES {
        Ok(merges)
    } else {
        Err(Error("the vocabulary is shorter than expected".into()))
    }
}

fn join_pair(word: Vec<String>, (first, second): &(String, String)) -> Vec<String> {
    let mut joined = Vec::with_capacity(word.len());
    let mut parts = word.into_iter().peekable();
    while let Some(part) = parts.next() {
        if &part == first && parts.peek() == Some(second) {
            parts.next();
            joined.push(format!("{first}{second}"));
        } else {
            joined.push(part);
        }
    }
    joined
}

/// GPT-2's printable stand-ins for the 256 byte values: printable bytes
/// stand for themselves, the rest for characters from 256 upwards.
fn byte_chars() -> [char; 256] {
    let printable = |b: u8| matches!(b, b'!'..=b'~' | 0xa1..=0xac | 0xae..=0xff);
    let mut chars = ['\0'; 256];
    let mut next = 256_u32;
    for (b, slot) in (0..=255_u8).zip(&mut chars) {
        *slot = if printable(b) {
            char::from(b)
        } else {
            let stand_in = char::from_u32(next).unwrap_or('?');
            next += 1;
            stand_in
        };
    }
    chars
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A vocabulary of a few merges, gzipped as published.
    fn tiny() -> Bpe {
        let mut text = String::from("#version: 0.2\n");
        let mut merges = vec!["h e", "he l", "hel l", "hell o</w>", "s e", "a </w>"];
        let filler: Vec<String> = (0..MERGES).map(|n| format!("q{n} z")).collect();
        merges.extend(filler.iter().map(String::as_str));
        text.push_str(&merges[..MERGES].join("\n"));
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        std::io::Write::write_all(&mut gz, text.as_bytes()).expect("gzip");
        Bpe::from_gzip(&gz.finish().expect("gzip")).expect("vocabulary")
    }

    #[test]
    fn words_are_merged_in_the_learnt_order() {
        let bpe = tiny();
        assert_eq!(bpe.merge("hello"), ["hello</w>"]);
        assert_eq!(bpe.merge("sea"), ["se", "a</w>"]);
        let tokens = bpe.encode("  HELLO   sea! ");
        let id = |piece: &str| bpe.ids[piece];
        assert_eq!(
            tokens,
            [bpe.start, id("hello</w>"), id("se"), id("a</w>"), id("!</w>"), bpe.end]
        );
    }

    #[test]
    fn long_text_is_cut_to_what_the_model_reads() {
        let bpe = tiny();
        let tokens = bpe.encode(&"a ".repeat(200));
        assert_eq!(tokens.len(), CONTEXT);
        assert_eq!(tokens.last(), Some(&bpe.end));
    }

    #[test]
    fn every_byte_has_its_own_printable_stand_in() {
        let chars = byte_chars();
        assert_eq!(chars[usize::from(b'a')], 'a');
        assert_eq!(chars[usize::from(b' ')], '\u{120}');
        let distinct: std::collections::HashSet<_> = chars.iter().collect();
        assert_eq!(distinct.len(), 256);
        assert!(Bpe::from_gzip(b"not gzip").is_err());
    }
}
