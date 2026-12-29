use super::*;

/// The half of the detail and that of what is finer in a line, for
/// `widen` to put back together.
fn halved(line: &[i32]) -> Halves {
    let evens: Vec<i32> = line.iter().step_by(2).copied().collect();
    let next = |at: usize| evens.get(at + 1).or_else(|| evens.last()).copied().unwrap_or(0);
    let high: Vec<i32> = line
        .iter()
        .skip(1)
        .step_by(2)
        .enumerate()
        .map(|(at, &odd)| odd - ((evens[at] + next(at)) >> 1))
        .collect();
    let near = |at: usize| high[at.min(high.len() - 1)];
    let low =
        |(at, &even): (usize, &i32)| even + ((near(at.saturating_sub(1)) + near(at) + 2) >> 2);
    (evens.iter().enumerate().map(low).collect(), high)
}

/// A line's halves, or those of many.
type Halves = (Vec<i32>, Vec<i32>);

/// A plane's four bands: its low part, and what is finer across, down and
/// both ways.
pub(crate) fn apart(width: usize, plane: &[i32]) -> [Vec<i32>; 4] {
    let column = |x: usize| plane.iter().skip(x).step_by(width).copied().collect::<Vec<_>>();
    let columns: Vec<_> = (0..width).map(|x| halved(&column(x))).collect();
    let rows = |part: fn(&Halves) -> &Vec<i32>| -> Vec<Vec<i32>> {
        let long = part(&columns[0]).len();
        (0..long).map(|y| columns.iter().map(|column| part(column)[y]).collect()).collect()
    };
    let (upper, lower) = (rows(|halves| &halves.0), rows(|halves| &halves.1));
    let across = |rows: &[Vec<i32>]| -> Halves {
        let halves: Vec<_> = rows.iter().map(|row| halved(row)).collect();
        (
            halves.iter().flat_map(|half| half.0.clone()).collect(),
            halves.iter().flat_map(|half| half.1.clone()).collect(),
        )
    };
    let ((low, finer_across), (finer_down, both)) = (across(&upper), across(&lower));
    [low, finer_across, finer_down, both]
}

#[test]
fn a_plane_comes_back_from_its_bands_whatever_its_size() {
    let jump = |at: u32| i32::from(at.wrapping_mul(2_654_435_761).to_be_bytes()[0]) - 128;
    for (width, height) in [(16_usize, 12_usize), (17, 12), (16, 13), (17, 13)] {
        let plane: Vec<i32> =
            (0..width * height).map(|at| jump(u32::try_from(at).unwrap_or(0))).collect();
        let [low, across, down, both] = apart(width, &plane);
        assert_eq!(low.len(), width.div_ceil(2) * height.div_ceil(2));
        assert_eq!(joined(width, &low, &[across, down, both]), plane, "{width} by {height}");
    }
}

#[test]
fn an_even_plane_is_all_in_its_low_part() {
    let [low, across, down, both] = apart(16, &[7; 192]);
    assert_eq!(low, vec![7; 48]);
    assert!([across, down, both].concat().iter().all(|&finer| finer == 0));
}
