//! Where each thumbnail goes: squares stretched to fill the width, in runs
//! of months with a heading over each when the photos are in date order, or
//! in groups of copies or bursts.

use std::sync::Arc;

use eframe::egui::Rangef;
use sin_cast::{NearestFrom, SaturatingFrom};
use sin_catalog::When;
use sin_catalog::when::{Days, days_text, month_of};

use super::copies::Run;

/// Between thumbnails.
pub(super) const GAP: f32 = 4.0;
/// A heading's height, over the first row of its run.
pub(super) const HEADING: f32 = 34.0;

/// The month a photo was taken in, or the days it may have been on, as the
/// first and the last; `None` for photos without a date.
pub(super) type Period = Option<Days>;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Row {
    /// How many photos come before it.
    pub first: usize,
    pub count: usize,
    /// Its thumbnails' upper edge.
    pub top: f32,
    /// What to say over it, when it starts a run.
    pub heading: Option<Arc<str>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Layout {
    pub rows: Vec<Row>,
    /// A thumbnail's width and height.
    pub side: f32,
    pub height: f32,
}

/// How many thumbnails near `wanted` fit across `width`, and their size
/// once stretched to fill it.
pub(super) fn squares(width: f32, wanted: f32) -> (usize, f32) {
    let columns = ((width + GAP) / (wanted + GAP)).round().max(1.0);
    ((usize::saturating_from(columns)), ((width + GAP) / columns - GAP).max(1.0))
}

/// Where each run of photos starts: at a new month, unless the run before
/// would not fill a row.
fn starts(periods: &[Period], columns: usize) -> Vec<usize> {
    let mut starts = vec![0];
    for (at, pair) in periods.windows(2).enumerate() {
        let turned = pair.first() != pair.last();
        let filled = starts.last().is_some_and(|start| at + 1 - start >= columns);
        starts.extend((turned && filled).then_some(at + 1));
    }
    starts
}

impl Layout {
    /// Lays out photos taken then, with headings.
    pub(super) fn by_period(periods: &[Period], (columns, side): (usize, f32)) -> Self {
        let starts = starts(periods, columns);
        let ends = starts.iter().skip(1).copied().chain([periods.len()]);
        let runs = starts.iter().copied().zip(ends).filter_map(|(first, end)| {
            let run = periods.get(first..end)?;
            let name = name_of((*run.first()?, *run.last()?));
            Some((run.len(), name.into()))
        });
        Self::by_run(runs, (columns, side))
    }

    /// Lays out runs of this many photos, each under its own heading.
    pub(super) fn by_run(
        runs: impl IntoIterator<Item = Run>,
        (columns, side): (usize, f32),
    ) -> Self {
        let mut layout = Self { side, ..Self::default() };
        let mut first = 0;
        for (count, name) in runs {
            layout.height += HEADING;
            layout.add((first, first + count), columns);
            layout.name(first, name);
            first += count;
        }
        layout
    }

    /// Lays out this many photos with no headings.
    pub(super) fn plain(count: usize, (columns, side): (usize, f32)) -> Self {
        let mut layout = Self { side, ..Self::default() };
        layout.add((0, count), columns);
        layout
    }

    fn add(&mut self, (start, end): (usize, usize), columns: usize) {
        for first in (start..end).step_by(columns) {
            let count = columns.min(end - first);
            self.rows.push(Row { first, count, top: self.height, heading: None });
            self.height += self.side + GAP;
        }
    }

    /// Puts a heading over the row that starts with the photo `first`.
    fn name(&mut self, first: usize, heading: Arc<str>) {
        let row = self.row_of(first).and_then(|row| self.rows.get_mut(row));
        if let Some(row) = row {
            row.heading = Some(heading);
        }
    }

    /// The rows any part of which is between `top` and `bottom`.
    pub(super) fn between(&self, Rangef { min: top, max: bottom }: Rangef) -> &[Row] {
        let start = self.rows.partition_point(|row| row.top + self.side < top);
        let end = self.rows.partition_point(|row| row.top - HEADING <= bottom);
        self.rows.get(start..end.max(start)).unwrap_or_default()
    }

    /// How many rows are in view from top to bottom, and at least one.
    pub(super) fn page(&self, view: Rangef) -> isize {
        let whole = |row: &&Row| row.top >= view.min && row.top + self.side <= view.max;
        signed(self.between(view).iter().filter(whole).count()).max(1)
    }

    /// The row the photo at this position is in.
    pub(super) fn row_of(&self, position: usize) -> Option<usize> {
        self.rows.partition_point(|row| row.first <= position).checked_sub(1)
    }

    /// How far the photo `rows` rows on from this position is, in the same
    /// column, or the last column that row has.
    pub(super) fn down(&self, position: usize, rows: isize) -> isize {
        let Some(at) = self.row_of(position) else { return 0 };
        let to = at.saturating_add_signed(rows).min(self.rows.len().saturating_sub(1));
        let (Some(from), Some(to)) = (self.rows.get(at), self.rows.get(to)) else { return 0 };
        let across = (position - from.first).min(to.count.saturating_sub(1));
        signed(to.first + across) - signed(position)
    }

    /// A column's left edge.
    pub(super) fn left(&self, column: usize) -> f32 {
        f32::nearest_from(column) * (self.side + GAP)
    }
}

fn signed(count: usize) -> isize {
    isize::try_from(count).unwrap_or(isize::MAX)
}

/// The heading for a run from `first` to `last`, whichever way round.
pub(super) fn name_of((first, last): (Period, Period)) -> String {
    match (first, last) {
        (None, None) => "No date".to_owned(),
        (Some(days), None) | (None, Some(days)) => format!("{} and no date", days_text(days)),
        (Some(one), Some(other)) if one == other => said(one),
        (Some(one), Some(other)) => between(one.min(other), one.max(other)),
    }
}

fn between(first: Days, last: Days) -> String {
    let known = [first, last].into_iter().all(|days| month_of(days).is_some());
    let rough = || format!("{} \u{2013} {}", said(first), said(last));
    if known { days_text((first.0, last.1)) } else { rough() }
}

/// The days as someone would say them: `1980s`.
fn said((from, to): Days) -> String {
    When::Between(from, to).to_string()
}

#[cfg(test)]
mod tests;
