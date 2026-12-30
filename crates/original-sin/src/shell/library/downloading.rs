//! Downloading a model the first time it is needed: counted in the status
//! line like the work it is for, and ended when that is stopped.

use std::io::{self, Write};
use std::sync::atomic::{AtomicU64, Ordering};

use sin_cast::SaturatingFrom;
use sin_cloud::http::{Failure, Request, Transport};
use sin_engine::Cancel;

use super::super::Post;
use crate::app::tasks::{Kind, Msg};

const MEGABYTE: u64 = 1_000_000;

/// The network, as work of one kind uses it to fetch a model of so many
/// megabytes.
pub(super) struct Downloading<'a> {
    web: &'a dyn Transport,
    cancel: &'a Cancel,
    post: &'a Post,
    /// What the model is for, and how many megabytes it is.
    model: (Kind, u64),
    /// The bytes that have come in.
    came: AtomicU64,
}

impl<'a> Downloading<'a> {
    pub(super) const fn new(
        (web, cancel): (&'a dyn Transport, &'a Cancel),
        post: &'a Post,
        model: (Kind, u64),
    ) -> Self {
        Self { web, cancel, post, model, came: AtomicU64::new(0) }
    }

    fn tell(&self, came: u64) {
        let (kind, megabytes) = self.model;
        let done = usize::saturating_from((came / MEGABYTE).min(megabytes));
        self.post.send(Msg::Fetching(kind, done, usize::saturating_from(megabytes)));
    }

    /// Counts what came in, and tells of each megabyte.
    fn count(&self, bytes: usize) {
        let bytes = u64::saturating_from(bytes);
        let before = self.came.fetch_add(bytes, Ordering::Relaxed);
        if (before + bytes) / MEGABYTE > before / MEGABYTE {
            self.tell(before + bytes);
        }
    }
}

impl Transport for Downloading<'_> {
    fn fetch(&self, request: &Request) -> Result<Vec<u8>, Failure> {
        self.web.fetch(request)
    }

    fn stream(&self, request: &Request, sink: &mut dyn Write) -> Result<u64, Failure> {
        self.tell(self.came.load(Ordering::Relaxed));
        let came = self.web.stream(request, &mut Counted { sink, download: self });
        came.map_err(|why| if self.cancel.is_requested() { Failure::Cancelled } else { why })
    }
}

/// Counts what is written, and refuses more once the work is to stop.
struct Counted<'a> {
    sink: &'a mut dyn Write,
    download: &'a Downloading<'a>,
}

impl Write for Counted<'_> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.download.cancel.is_requested() {
            return Err(io::Error::other("cancelled"));
        }
        let written = self.sink.write(bytes)?;
        self.download.count(written);
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.sink.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shell::tests::{Canned, post};

    /// What came of downloading so many bytes, and what was told meanwhile.
    fn downloaded(bytes: usize, cancel: &Cancel) -> (Result<u64, Failure>, Vec<(usize, usize)>) {
        let (post, inbox) = post();
        let web = Canned::new(Ok(vec![7; bytes]));
        let download = Downloading::new((web.as_ref(), cancel), &post, (Kind::Learn, 3));
        let mut sink = Vec::new();
        let came = download.stream(&Request::get("https://model"), &mut sink);
        assert_eq!(sink.len(), came.as_ref().map_or(0, |_| bytes));
        let told = inbox.try_iter().filter_map(|msg| match msg {
            crate::app::Msg::Tasks(Msg::Fetching(Kind::Learn, done, total)) => Some((done, total)),
            _ => None,
        });
        (came, told.collect())
    }

    #[test]
    fn a_download_is_counted_in_megabytes() {
        let (came, told) = downloaded(2_500_000, &Cancel::default());
        assert_eq!(came, Ok(2_500_000));
        assert_eq!(told, [(0, 3), (2, 3)]);
    }

    #[test]
    fn each_megabyte_is_told_of_once_however_it_comes_in() {
        let ((post, inbox), web) = (post(), Canned::new(Ok(vec![7; 3])));
        let cancel = Cancel::default();
        let download = Downloading::new((web.as_ref(), &cancel), &post, (Kind::Learn, 3));
        let mut sink = Vec::new();
        let mut counted = Counted { sink: &mut sink, download: &download };
        for bytes in [600_000, 400_000, 700_000, 900_000] {
            counted.write_all(&vec![7; bytes]).expect("it goes on");
        }
        let told = inbox.try_iter().filter_map(|msg| match msg {
            crate::app::Msg::Tasks(Msg::Fetching(Kind::Learn, done, _)) => Some(done),
            _ => None,
        });
        assert_eq!(told.collect::<Vec<_>>(), [1, 2]);
        assert_eq!(download.fetch(&Request::get("https://model")), Ok(vec![7; 3]));
    }

    /// A disk that says only at the end that it is full.
    struct Full;

    impl Write for Full {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Err(io::ErrorKind::StorageFull.into())
        }
    }

    #[test]
    fn a_disk_that_could_not_take_it_all_is_told_of() {
        let ((post, _inbox), web) = (post(), Canned::new(Ok(Vec::new())));
        let cancel = Cancel::default();
        let download = Downloading::new((web.as_ref(), &cancel), &post, (Kind::Learn, 3));
        let ended = Counted { sink: &mut Full, download: &download }.flush();
        assert!(ended.is_err_and(|why| why.kind() == io::ErrorKind::StorageFull));
    }

    #[test]
    fn a_download_ends_when_its_work_is_stopped() {
        let cancel = Cancel::default();
        cancel.request();
        let (came, told) = downloaded(10, &cancel);
        assert_eq!(came, Err(Failure::Cancelled));
        assert_eq!(told, [(0, 3)]);
    }
}
