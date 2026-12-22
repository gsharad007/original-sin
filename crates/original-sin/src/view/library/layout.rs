//! Where each thumbnail goes: squares stretched to fill the width, in runs
//! of months with a heading over each when the photos are in date order.

use eframe::egui::Rangef;
use sin_cast::{NearestFrom, SaturatingFrom};

use super::sidebar::month_name;

/// Between thumbnails.
pub(super) const GAP: f32 = 4.0;
/// A heading's height, over the first row of its run.
pub(super) const HEADING: f32 = 34.0;

/// A year and month; `None` for photos without a date.
pub(super) type Month = Option<(i32, u8)>;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Row {
    /// How many photos come before it.
    pub first: usize,
    pub count: usize,
    /// Its thumbnails' upper edge.
    pub top: f32,
    /// The run it starts, by the months at its start and end.
    pub heading: Option<(Month, Month)>,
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
fn starts(months: &[Month], columns: usize) -> Vec<usize> {
    let mut starts = vec![0];
    for (at, pair) in months.windows(2).enumerate() {
        let turned = pair.first() != pair.last();
        let filled = starts.last().is_some_and(|start| at + 1 - start >= columns);
        starts.extend((turned && filled).then_some(at + 1));
    }
    starts
}

impl Layout {
    /// Lays out photos taken in these months, with headings.
    pub(super) fn by_month(months: &[Month], (columns, side): (usize, f32)) -> Self {
        let mut layout = Self { side, ..Self::default() };
        let starts = starts(months, columns);
        let ends = starts.iter().skip(1).copied().chain([months.len()]);
        for (first, end) in starts.iter().copied().zip(ends) {
            layout.height += HEADING;
            layout.add((first, end), columns);
            layout.name(first, months.get(first).copied().zip(months.get(end - 1).copied()));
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
    fn name(&mut self, first: usize, heading: Option<(Month, Month)>) {
        let row = self.row_of(first).and_then(|row| self.rows.get_mut(row));
        if let Some(row) = row {
            row.heading = heading;
        }
    }

    /// The rows any part of which is between `top` and `bottom`.
    pub(super) fn between(&self, Rangef { min: top, max: bottom }: Rangef) -> &[Row] {
        let start = self.rows.partition_point(|row| row.top + self.side < top);
        let end = self.rows.partition_point(|row| row.top - HEADING <= bottom);
        self.rows.get(start..end.max(start)).unwrap_or_default()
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
pub(super) fn name_of((first, last): (Month, Month)) -> String {
    match (first.min(last), first.max(last)) {
        (None, None) => "No date".to_owned(),
        (None, Some(month)) => format!("{} and no date", full(month)),
        (Some(from), Some(to)) if from == to => full(from),
        (Some(from), Some(to)) if from.0 == to.0 => {
            format!("{} \u{2013} {}", month_name(from.1), full(to))
        }
        (Some(from), to) => format!("{} \u{2013} {}", full(from), to.map(full).unwrap_or_default()),
    }
}

fn full((year, month): (i32, u8)) -> String {
    format!("{} {year}", month_name(month))
}

#[cfg(test)]
mod tests {
    use super::*;

    const JUNE: Month = Some((2023, 6));
    const MAY: Month = Some((2023, 5));

    #[test]
    fn squares_fill_the_width() {
        assert_eq!(squares(50.0, 100.0), (1, 50.0));
        let (columns, side) = squares(1000.0, 144.0);
        assert_eq!(columns, 7);
        assert!((7.0f32.mul_add(side, 6.0 * GAP) - 1000.0).abs() < 0.01);
    }

    #[test]
    fn each_month_that_fills_a_row_gets_a_heading() {
        let months = [vec![JUNE; 5], vec![MAY; 2], vec![None; 1]].concat();
        let layout = Layout::by_month(&months, (3, 100.0));
        let rows: Vec<_> = layout.rows.iter().map(|r| (r.first, r.count)).collect();
        assert_eq!(rows, [(0, 3), (3, 2), (5, 3)]);
        let headings: Vec<_> = layout.rows.iter().filter_map(|r| r.heading).map(name_of).collect();
        assert_eq!(headings, ["June 2023", "May 2023 and no date"]);
        assert!((layout.rows[0].top - HEADING).abs() < 0.01);
        assert!((layout.height - 3.0f32.mul_add(100.0 + GAP, 2.0 * HEADING)).abs() < 0.01);
    }

    #[test]
    fn runs_are_named_by_the_months_they_span() {
        assert_eq!(name_of((JUNE, MAY)), "May \u{2013} June 2023");
        assert_eq!(name_of((JUNE, Some((2022, 12)))), "December 2022 \u{2013} June 2023");
        assert_eq!(name_of((None, None)), "No date");
    }

    #[test]
    fn moving_down_keeps_the_column_where_it_can() {
        let layout = Layout::plain(8, (3, 100.0));
        assert_eq!(layout.rows.len(), 3);
        assert_eq!(layout.down(1, 1), 3);
        assert_eq!(layout.down(5, 1), 2, "the last row has two");
        assert_eq!(layout.down(7, 1), 0);
        assert_eq!(layout.down(4, -9), -3);
        assert_eq!(Layout::default().down(0, 1), 0);
    }

    #[test]
    fn only_the_rows_in_view_are_drawn() {
        let layout = Layout::plain(300, (3, 100.0));
        let seen = layout.between(Rangef::new(1040.0, 1240.0));
        assert!(seen.len() <= 4, "{}", seen.len());
        assert!(seen.first().is_some_and(|row| row.top <= 1040.0));
        assert!(seen.last().is_some_and(|row| row.top + 100.0 >= 1240.0));
        assert_eq!(layout.row_of(299), Some(99));
    }
}
