/// A stage of a scan or a copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Listing the files in both folders.
    Listing,
    /// Reading the library's files.
    ReadingLibrary,
    /// Reading the Takeout's files.
    ReadingTakeout,
    /// Judging the Takeout's files against the library.
    Comparing,
    /// Looking at the pictures of files still undecided, in a deep scan.
    Looking,
    /// Copying files into the library.
    Copying,
}

/// How far a stage has got.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    /// The stage.
    pub phase: Phase,
    /// How many of its items are done.
    pub done: usize,
    /// How many items it has.
    pub total: usize,
}

pub(crate) type Report<'a> = &'a (dyn Fn(Progress) + Sync);
