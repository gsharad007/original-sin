//! Files that are downloaded whole and as they were published, or not at
//! all.

use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::http::{Failure, Request, Transport};

/// A file to download, and what is known of it.
#[derive(Debug, Clone, Copy)]
pub struct Published<'a> {
    /// Where it is.
    pub url: &'a str,
    /// Its size.
    pub bytes: u64,
    /// In lower-case hex.
    pub sha256: &'a str,
}

/// Saves what is `published` as `file`, which appears only once it is known to
/// have the size and SHA-256 it was published with.
///
/// # Errors
///
/// Fails when the download fails or differs from what was published.
pub fn save(
    transport: &dyn Transport,
    published: Published<'_>,
    file: &Path,
) -> Result<(), Failure> {
    let folder = file.parent().ok_or_else(|| Failure::Io("no folder for the file".into()))?;
    fs::create_dir_all(folder)?;
    let partial = file.with_extension("partial");
    let result =
        download(transport, published, &partial).and_then(|()| Ok(fs::rename(&partial, file)?));
    result.inspect_err(|_| drop(fs::remove_file(&partial)))
}

fn download(
    transport: &dyn Transport,
    published: Published<'_>,
    partial: &Path,
) -> Result<(), Failure> {
    let mut sink = Hashing { file: File::create(partial)?, sha: Sha256::new() };
    let bytes = transport.stream(&Request::get(published.url), &mut sink)?;
    sink.file.sync_all()?;
    let sha = hex(&sink.sha.finalize());
    if (bytes, sha.as_str()) == (published.bytes, published.sha256) {
        return Ok(());
    }
    let differs = format!("not the file that was published ({bytes} bytes, sha256 {sha})");
    Err(Failure::Format(differs))
}

fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .try_fold(String::with_capacity(2 * bytes.len()), |mut hex, byte| {
            write!(hex, "{byte:02x}").map(|()| hex)
        })
        .unwrap_or_default()
}

/// The SHA-256 of `bytes`, in lower-case hex.
#[must_use]
pub fn sum(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// Writes to the file and hashes what passes through.
struct Hashing<W> {
    file: W,
    sha: Sha256,
}

impl<W: Write> Write for Hashing<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let written = self.file.write(bytes)?;
        self.sha.update(bytes.get(..written).unwrap_or_default());
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flush_reaches_the_file() {
        let file = io::BufWriter::new(Vec::new());
        let mut sink = Hashing { file, sha: Sha256::new() };
        sink.write_all(b"bytes").expect("written");
        assert!(sink.file.get_ref().is_empty(), "still held back");
        sink.flush().expect("flushed");
        assert_eq!(sink.file.get_ref(), b"bytes");
        assert_eq!(hex(&sink.sha.finalize()), sum(b"bytes"));
    }
}
