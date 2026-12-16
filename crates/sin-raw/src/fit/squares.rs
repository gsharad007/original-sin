use super::{PULL, TYPICAL};

/// The matrix each colour of the JPEG is best made from, by least squares
/// weighted by how much each patch counts, pulled towards a typical
/// camera's matrix with this photo's white balance.
pub(super) fn matrix(
    light: &[([f64; 4], f64)],
    targets: &[[f64; 3]],
    offset: bool,
) -> Option<[[f64; 4]; 3]> {
    let size = if offset { 4 } else { 3 };
    let mut normal = [[0.0; 4]; 4];
    for (camera, weight) in light {
        for (row, &across) in normal.iter_mut().zip(camera).take(size) {
            for (cell, &down) in row.iter_mut().zip(camera).take(size) {
                *cell = (weight * across).mul_add(down, *cell);
            }
        }
    }
    let gains = gains(light, targets, &normal);
    let pull = PULL * (normal[0][0] + normal[1][1] + normal[2][2]) / 3.0;
    let mut matrix = [[0.0; 4]; 3];
    for (row, (out, usual)) in matrix.iter_mut().zip(TYPICAL).enumerate() {
        let mut typical = [0.0; 4];
        typical.iter_mut().zip(usual).zip(gains).for_each(|((t, u), g)| *t = u * g);
        *out = matrix_row(light, targets, row, (normal, size), (pull, typical))?;
    }
    Some(matrix)
}

/// The white balance alone, each colour from its own.
fn gains(light: &[([f64; 4], f64)], targets: &[[f64; 3]], normal: &[[f64; 4]; 4]) -> [f64; 3] {
    let mut top = [0.0; 3];
    for ((camera, weight), target) in light.iter().zip(targets) {
        top.iter_mut().zip(camera).zip(target).for_each(|((sum, c), t)| *sum += weight * c * t);
    }
    let diagonal = [normal[0][0], normal[1][1], normal[2][2]];
    let mut gains = top;
    gains.iter_mut().zip(diagonal).for_each(|(gain, d)| *gain /= d.max(f64::EPSILON));
    gains
}

/// One row of the matrix: the normal equations of the patches with the
/// pull towards the typical row added.
#[expect(
    clippy::indexing_slicing,
    reason = "k runs below size, at most four as asserted, over arrays of four; row is below three"
)]
fn matrix_row(
    light: &[([f64; 4], f64)],
    targets: &[[f64; 3]],
    row: usize,
    (mut system, size): ([[f64; 4]; 4], usize),
    (pull, typical): (f64, [f64; 4]),
) -> Option<[f64; 4]> {
    debug_assert!(size <= 4 && row < 3, "a row of a three by four matrix");
    let mut right = [0.0; 4];
    for ((camera, weight), target) in light.iter().zip(targets) {
        for k in 0..size {
            right[k] = (weight * camera[k]).mul_add(target[row], right[k]);
        }
    }
    for k in 0..size {
        system[k][k] += pull;
        right[k] = pull.mul_add(typical[k], right[k]);
    }
    solve(system, right, size)
}
/// Solves a small system by Gaussian elimination, picking the largest
/// pivot; none when it has no single answer.
#[expect(
    clippy::indexing_slicing,
    reason = "rows, columns and pivots run below size, at most four as asserted, over arrays of four"
)]
pub(super) fn solve(
    mut system: [[f64; 4]; 4],
    mut right: [f64; 4],
    size: usize,
) -> Option<[f64; 4]> {
    debug_assert!(size <= 4, "a system of at most four unknowns");
    for column in 0..size {
        let pivot = (column..size)
            .max_by(|&a, &b| system[a][column].abs().total_cmp(&system[b][column].abs()))?;
        if system[pivot][column].abs() < 1e-12 {
            return None;
        }
        system.swap(column, pivot);
        right.swap(column, pivot);
        for row in column + 1..size {
            let factor = system[row][column] / system[column][column];
            for k in column..size {
                system[row][k] = (-factor).mul_add(system[column][k], system[row][k]);
            }
            right[row] = (-factor).mul_add(right[column], right[row]);
        }
    }
    back_substituted(&system, &right, size)
}

/// The answer of a system already made triangular.
#[expect(
    clippy::indexing_slicing,
    reason = "rows and k run below size, at most four as asserted, over arrays of four"
)]
fn back_substituted(system: &[[f64; 4]; 4], right: &[f64; 4], size: usize) -> Option<[f64; 4]> {
    debug_assert!(size <= 4, "a system of at most four unknowns");
    let mut out = [0.0; 4];
    for row in (0..size).rev() {
        let known: f64 = (row + 1..size).map(|k| system[row][k] * out[k]).sum();
        out[row] = (right[row] - known) / system[row][row];
    }
    out.iter().all(|v| v.is_finite()).then_some(out)
}
