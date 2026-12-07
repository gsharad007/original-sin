#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Listing,
    ReadingLibrary,
    ReadingTakeout,
    Comparing,
    Looking,
    Copying,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    pub phase: Phase,
    pub done: usize,
    pub total: usize,
}

pub(crate) type Report<'a> = &'a (dyn Fn(Progress) + Sync);
