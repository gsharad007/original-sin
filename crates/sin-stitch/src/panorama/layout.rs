//! Where every photo lies on the panorama, from how pairs of them lie
//! against each other.
//!
//! The photo that overlaps the others most is placed first, and the
//! others from it along the strongest overlaps, a maximum spanning tree.
//! Then all are fitted again together to every overlap that agrees with
//! that placing, by least squares, so that small errors do not add up
//! along the row; an overlap that closes a full circle disagrees and is
//! left out. The photo in the middle is the anchor: the panorama is drawn
//! on its cylinder, as level as it was taken.

use super::fit::{Link, Point, Similarity};

/// Matches from each overlap used in the final fit.
const MOST_PAIRS: usize = 40;
/// How far apart, in pixels of the small photos, an overlap's matches may
/// lie once placed, at the median, and still agree with the placing.
const AGREE: f64 = 8.0;

/// How each photo's cylinder lies on the anchor's, and which photo is the
/// anchor; or the first photo that overlaps none of the others.
pub(super) fn layout(count: usize, links: &[Link]) -> Result<(usize, Vec<Similarity>), usize> {
    let anchor = anchor(count, links);
    let placed = spanning(count, anchor, links)?;
    let agreeing: Vec<&Link> = links.iter().filter(|link| agrees(link, &placed)).collect();
    Ok(centred(&refined(anchor, &placed, &agreeing).unwrap_or(placed)))
}

/// The photo in the middle of the panorama, and every photo placed on its
/// cylinder.
fn centred(placed: &[Similarity]) -> (usize, Vec<Similarity>) {
    let middles: Vec<Point> = placed.iter().map(|place| place.apply((0.0, 0.0))).collect();
    let halfway = |pick: fn(&Point) -> f64| {
        let values = middles.iter().map(pick);
        f64::midpoint(values.clone().fold(f64::MAX, f64::min), values.fold(f64::MIN, f64::max))
    };
    let centre = (halfway(|middle| middle.0), halfway(|middle| middle.1));
    let off: Vec<f64> = middles.iter().map(|&middle| distance(middle, centre)).collect();
    let nearest = off.iter().enumerate().min_by(|a, b| a.1.total_cmp(b.1));
    let middle = nearest.map_or(0, |(photo, _)| photo);
    let onto = placed.get(middle).map_or(Similarity::SAME, |place| place.inverse());
    (middle, placed.iter().map(|place| place.then(onto)).collect())
}

/// The photo with the most matches to the others, the first if alike.
fn anchor(count: usize, links: &[Link]) -> usize {
    let strength = |photo: usize| -> usize {
        let ends = links.iter().filter(|link| link.from == photo || link.to == photo);
        ends.map(|link| link.pairs.len()).sum()
    };
    (0..count).rev().max_by_key(|&photo| strength(photo)).unwrap_or(0)
}

/// Each photo placed from the anchor along the strongest links.
fn spanning(count: usize, anchor: usize, links: &[Link]) -> Result<Vec<Similarity>, usize> {
    let mut placed: Vec<Option<Similarity>> = vec![None; count];
    placed.get_mut(anchor).into_iter().for_each(|slot| *slot = Some(Similarity::SAME));
    let at = |placed: &[Option<Similarity>], photo: usize| placed.get(photo).copied().flatten();
    loop {
        let reaching = (links.iter())
            .filter(|link| at(&placed, link.from).is_some() != at(&placed, link.to).is_some());
        let Some(link) = reaching.max_by_key(|link| link.pairs.len()) else { break };
        let (photo, place) = match (at(&placed, link.from), at(&placed, link.to)) {
            (Some(from), None) => (link.to, link.map.inverse().then(from)),
            (None, Some(to)) => (link.from, link.map.then(to)),
            _ => break,
        };
        let Some(slot) = placed.get_mut(photo) else { break };
        *slot = Some(place);
    }
    placed
        .iter()
        .map(|place| place.ok_or(()))
        .collect::<Result<_, ()>>()
        .map_err(|()| placed.iter().position(Option::is_none).unwrap_or(0))
}

/// Whether the link's matches land together once placed.
fn agrees(link: &Link, placed: &[Similarity]) -> bool {
    let (Some(from), Some(to)) = (placed.get(link.from), placed.get(link.to)) else { return false };
    let mut apart: Vec<f64> =
        link.pairs.iter().map(|&(p, q)| distance(from.apply(p), to.apply(q))).collect();
    apart.sort_by(f64::total_cmp);
    apart.get(apart.len() / 2).is_some_and(|median| *median < AGREE)
}

fn distance(p: Point, q: Point) -> f64 {
    (p.0 - q.0).hypot(p.1 - q.1)
}

/// Every photo but the anchor placed again so that the agreeing links'
/// matches land as near together as can be.
fn refined(anchor: usize, placed: &[Similarity], links: &[&Link]) -> Option<Vec<Similarity>> {
    let mut normal = Normal::new(4 * placed.len().saturating_sub(1));
    for link in links {
        let step = link.pairs.len().div_ceil(MOST_PAIRS).max(1);
        for &pair in link.pairs.iter().step_by(step) {
            for across in [true, false] {
                let (row, known) = equation(anchor, normal.right.len(), link, pair, across);
                normal.add(&row, -known);
            }
        }
    }
    let solved = normal.solve()?;
    let place = |photo: usize| {
        let found = unknown(anchor, photo).and_then(|at| solved.get(at..at + 4)?.try_into().ok());
        found.map_or(Similarity::SAME, |[a, b, x, y]: [f64; 4]| Similarity { a, b, x, y })
    };
    Some((0..placed.len()).map(place).collect())
}

/// Where a photo's `(a, b, x, y)` begin among the unknowns; the anchor's
/// are known.
fn unknown(anchor: usize, photo: usize) -> Option<usize> {
    (photo != anchor).then(|| 4 * (photo - usize::from(photo > anchor)))
}

/// That a match's two points land at the same place across, or down: the
/// unknowns' terms, and what is known.
fn equation(
    anchor: usize,
    size: usize,
    link: &Link,
    (p, q): (Point, Point),
    across: bool,
) -> (Vec<f64>, f64) {
    let mut row = vec![0.0; size];
    let mut known = 0.0;
    for (photo, point, sign) in [(link.from, p, 1.0_f64), (link.to, q, -1.0)] {
        match unknown(anchor, photo) {
            Some(at) => {
                for (slot, term) in row.iter_mut().skip(at).zip(terms(point, across)) {
                    *slot = sign.mul_add(term, *slot);
                }
            }
            None => known = sign.mul_add(if across { point.0 } else { point.1 }, known),
        }
    }
    (row, known)
}

/// What `(a, b, x, y)` are multiplied by to give the point's place across,
/// or down.
const fn terms((u, v): Point, across: bool) -> [f64; 4] {
    if across { [u, -v, 1.0, 0.0] } else { [v, u, 0.0, 1.0] }
}

/// The normal equations of a least squares fit, gathered one equation at
/// a time.
pub(super) struct Normal {
    matrix: Vec<Vec<f64>>,
    right: Vec<f64>,
}

impl Normal {
    pub(super) fn new(size: usize) -> Self {
        Self { matrix: vec![vec![0.0; size]; size], right: vec![0.0; size] }
    }

    /// Adds the equation `dot(row, unknowns) = value`.
    pub(super) fn add(&mut self, row: &[f64], value: f64) {
        let lines = self.matrix.iter_mut().zip(&mut self.right).zip(row);
        for ((line, right), &term) in lines.filter(|(_, term)| **term != 0.0) {
            for (slot, &other) in line.iter_mut().zip(row) {
                *slot = term.mul_add(other, *slot);
            }
            *right = term.mul_add(value, *right);
        }
    }

    /// The unknowns that fit best, by Gaussian elimination with the
    /// largest pivot; none if the equations do not settle them.
    #[expect(
        clippy::indexing_slicing,
        reason = "rows run below size, the side of the square matrix, as asserted"
    )]
    pub(super) fn solve(mut self) -> Option<Vec<f64>> {
        let size = self.right.len();
        debug_assert!(
            self.matrix.len() == size && self.matrix.iter().all(|line| line.len() == size),
            "a square system"
        );
        for column in 0..size {
            self.eliminate(column)?;
        }
        let mut solved = vec![0.0; size];
        for row in (0..size).rev() {
            let known: f64 = (row + 1..size).map(|at| self.matrix[row][at] * solved[at]).sum();
            solved[row] = (self.right[row] - known) / self.matrix[row][row];
        }
        solved.iter().all(|value| value.is_finite()).then_some(solved)
    }

    /// Clears the column below its largest value, brought to the diagonal.
    #[expect(
        clippy::indexing_slicing,
        reason = "rows and the column run below size, the side of the square matrix new makes"
    )]
    fn eliminate(&mut self, column: usize) -> Option<()> {
        let size = self.right.len();
        let size_at = |row: usize| self.matrix[row][column].abs();
        let pivot = (column..size).max_by(|&a, &b| size_at(a).total_cmp(&size_at(b)))?;
        if size_at(pivot) < 1e-12 {
            return None;
        }
        self.matrix.swap(column, pivot);
        self.right.swap(column, pivot);
        for row in column + 1..size {
            let factor = self.matrix[row][column] / self.matrix[column][column];
            let (above, below) = self.matrix.split_at_mut(row);
            for (slot, &value) in below[0][column..].iter_mut().zip(&above[column][column..]) {
                *slot = (-factor).mul_add(value, *slot);
            }
            self.right[row] = (-factor).mul_add(self.right[column], self.right[row]);
        }
        Some(())
    }
}
