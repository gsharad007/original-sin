//! Reads a file through a window that stays where it is, so that small
//! files side by side in a zip are read from the disk together.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use sin_cast::SaturatingFrom;

/// How much is read at once for who asks for less.
const WINDOW: usize = 65_536;

/// A file to read from. A clone reads the same file by itself, which it
/// opens when first read.
#[derive(Debug)]
pub(crate) struct Window {
    path: PathBuf,
    file: Option<File>,
    /// Where the open file is read next.
    reached: u64,
    /// Where what is asked for next starts.
    at: u64,
    /// What is held of the file, and where that starts.
    held: Vec<u8>,
    from: u64,
}

impl Window {
    pub(crate) fn on(path: &Path) -> Self {
        Self { path: path.to_path_buf(), file: None, reached: 0, at: 0, held: vec![], from: 0 }
    }

    fn opened(&mut self) -> io::Result<&mut File> {
        let file = self.file.take().map_or_else(|| File::open(&self.path), Ok)?;
        Ok(self.file.insert(file))
    }

    /// What is held of what comes next.
    fn ahead(&self) -> &[u8] {
        let passed = self.at.checked_sub(self.from).map(usize::saturating_from);
        passed.and_then(|passed| self.held.get(passed..)).unwrap_or_default()
    }

    /// Reads what comes next from the disk.
    fn fetch(&mut self, into: &mut [u8]) -> io::Result<usize> {
        let (at, reached) = (self.at, self.reached);
        let file = self.opened()?;
        if at != reached {
            file.seek(SeekFrom::Start(at))?;
        }
        let read = file.read(into)?;
        self.reached = at.saturating_add(u64::saturating_from(read));
        Ok(read)
    }

    fn move_on(&mut self) -> io::Result<()> {
        let mut held = std::mem::take(&mut self.held);
        held.resize(WINDOW, 0);
        let read = self.fetch(&mut held)?;
        held.truncate(read);
        (self.held, self.from) = (held, self.at);
        Ok(())
    }
}

impl Clone for Window {
    fn clone(&self) -> Self {
        Self { at: self.at, ..Self::on(&self.path) }
    }
}

impl Read for Window {
    fn read(&mut self, into: &mut [u8]) -> io::Result<usize> {
        if self.ahead().is_empty() && into.len() < WINDOW {
            self.move_on()?;
        }
        let is_held = !self.ahead().is_empty();
        let read = if is_held { self.ahead().read(into)? } else { self.fetch(into)? };
        self.at = self.at.saturating_add(u64::saturating_from(read));
        Ok(read)
    }
}

impl Seek for Window {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let at = match to {
            SeekFrom::Start(at) => Some(at),
            SeekFrom::Current(by) => self.at.checked_add_signed(by),
            SeekFrom::End(by) => self.opened()?.metadata()?.len().checked_add_signed(by),
        };
        self.at = at.ok_or(io::ErrorKind::InvalidInput)?;
        Ok(self.at)
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    /// A step of a reader: where to go, if anywhere, and how much to read.
    type Step = (Option<SeekFrom>, usize);

    fn steps() -> impl Strategy<Value = Vec<Step>> {
        let near = 0..250_000_u64;
        let to = prop_oneof![
            near.prop_map(SeekFrom::Start),
            (-90_000..90_000_i64).prop_map(SeekFrom::Current),
            (-250_000..9_000_i64).prop_map(SeekFrom::End),
        ];
        let size = prop_oneof![0..90_usize, 60_000..140_000_usize];
        prop::collection::vec((prop::option::of(to), size), 1..24)
    }

    fn told(reader: &mut (impl Read + Seek), (to, size): Step) -> (Option<u64>, Vec<u8>) {
        let at = reader.seek(to.unwrap_or(SeekFrom::Current(0))).ok();
        let mut read = Vec::new();
        let size = u64::saturating_from(size);
        reader.take(size).read_to_end(&mut read).expect("read");
        (at, read)
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]
        #[test]
        fn what_is_read_is_what_the_file_holds_there(steps in steps()) {
            let folder = tempfile::tempdir().expect("temp");
            let path = folder.path().join("a");
            let bytes: Vec<u8> = (0..200_000_u32).flat_map(u32::to_le_bytes).take(200_000).collect();
            std::fs::write(&path, &bytes).expect("written");
            let (mut window, mut plain) = (Window::on(&path), File::open(&path).expect("open"));
            for step in steps {
                prop_assert_eq!(told(&mut window, step), told(&mut plain, step));
            }
        }
    }

    #[test]
    fn files_side_by_side_are_read_at_once_and_a_clone_reads_by_itself() {
        let folder = tempfile::tempdir().expect("temp");
        let path = folder.path().join("a");
        std::fs::write(&path, vec![7; WINDOW + 9]).expect("written");
        let mut window = Window::on(&path);
        let mut small = [0; 30];
        for at in [0, 500, 90] {
            window.seek(SeekFrom::Start(at)).expect("there");
            window.read_exact(&mut small).expect("read");
        }
        let read = u64::saturating_from(WINDOW);
        assert_eq!((window.reached, window.held.len()), (read, WINDOW), "one read for all");
        let mut other = window.clone();
        assert!(other.file.is_none() && other.held.is_empty());
        assert_eq!(other.read(&mut small).expect("read"), small.len());
        assert_eq!((other.at, window.at), (150, 120));
    }

    #[test]
    fn what_fills_the_window_is_read_past_it() {
        let folder = tempfile::tempdir().expect("temp");
        let path = folder.path().join("a");
        std::fs::write(&path, vec![7; 2 * WINDOW]).expect("written");
        let held_after = |size: usize| {
            let mut window = Window::on(&path);
            assert_eq!(window.read(&mut vec![0; size]).expect("read"), size);
            window.held.len()
        };
        assert_eq!((held_after(WINDOW), held_after(WINDOW - 1)), (0, WINDOW));
    }

    #[test]
    fn a_file_that_is_gone_is_told_of_when_it_is_read() {
        let mut gone = Window::on(Path::new("/definitely/not/here"));
        assert_eq!(gone.read(&mut [0; 4]).expect_err("gone").kind(), io::ErrorKind::NotFound);
        assert!(gone.seek(SeekFrom::End(0)).is_err());
    }
}
