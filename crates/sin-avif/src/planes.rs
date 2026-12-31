//! Rows of samples read from the planes of a decoded picture.

use re_rav1d::{Picture, PixelLayout, PlanarImageComponent, Plane};
use sin_cast::{NearestFrom, SaturatingFrom};

/// One plane of a picture and how to find a sample in it.
pub(super) struct Samples {
    plane: Plane,
    stride: usize,
    wide: bool,
}

impl Samples {
    pub(super) fn of(picture: &Picture, component: PlanarImageComponent) -> Self {
        let stride = usize::try_from(picture.stride(component)).unwrap_or(0);
        Self { plane: picture.plane(component), stride, wide: picture.bit_depth() > 8 }
    }

    /// The samples along row `y` from the left, and noughts where the
    /// plane has none.
    pub(super) fn line(&self, y: usize, out: &mut [f32]) {
        let plane: &[u8] = &self.plane;
        let line = plane.get(y * self.stride..).unwrap_or_default();
        out.fill(0.0);
        if self.wide {
            let samples = out.iter_mut().zip(line.as_chunks::<2>().0);
            samples.for_each(|(slot, &two)| *slot = f32::from(u16::from_ne_bytes(two)));
        } else {
            out.iter_mut().zip(line).for_each(|(slot, &one)| *slot = f32::from(one));
        }
    }
}

/// The two colour planes, which may be half as wide, or half as wide and
/// high, as the luma plane.
pub(super) struct Chroma {
    u: Samples,
    v: Samples,
    /// Halved across, and halved down, as shifts.
    shifts: (usize, usize),
    /// The colour planes' size.
    size: (usize, usize),
}

impl Chroma {
    /// The samples of both colours where the pixels of luma row `y` are,
    /// blended from the four nearest, each sited midway between the luma
    /// pixels it covers.
    pub(super) fn line(&self, y: usize, ([u, v], spare): ([&mut [f32]; 2], &mut Vec<f32>)) {
        let place = sited(y, self.shifts.1, self.size.1);
        self.blended((&self.u, place), (u, spare));
        self.blended((&self.v, place), (v, spare));
    }

    fn blended(
        &self,
        (plane, (down, above, below)): (&Samples, (f32, usize, usize)),
        (out, spare): (&mut [f32], &mut Vec<f32>),
    ) {
        self.spread((plane, above), out);
        if down > 0.0 {
            spare.resize(out.len(), 0.0);
            self.spread((plane, below), spare);
            let both = out.iter_mut().zip(spare);
            both.for_each(|(top, bottom)| *top = (*bottom - *top).mul_add(down, *top));
        }
    }

    /// A row of a colour plane blended across to as many samples as luma
    /// has.
    fn spread(&self, (plane, y): (&Samples, usize), out: &mut [f32]) {
        if self.shifts.0 == 0 {
            return plane.line(y, out);
        }
        let mut coded = vec![0.0; self.size.0];
        plane.line(y, &mut coded);
        coded.extend(coded.last().copied());
        doubled(&coded, out);
    }
}

/// A row made twice as wide, its first sample half a pixel from the edge.
fn doubled(coded: &[f32], out: &mut [f32]) {
    let (first, rest) = out.split_at_mut(1);
    first.fill(coded.first().copied().unwrap_or_default());
    for (two, [left, right]) in rest.as_chunks_mut::<2>().0.iter_mut().zip(coded.array_windows()) {
        *two = [0.25, 0.75].map(|across| (right - left).mul_add(across, *left));
    }
}

/// Where luma position `at` falls among colour samples `shift` times
/// halved and `count` long: how far past the first of the two it lies
/// between, and the two.
fn sited(at: usize, shift: usize, count: usize) -> (f32, usize, usize) {
    let last = count.saturating_sub(1);
    match (shift, at) {
        (0, _) => (0.0, at, at),
        (_, 0) => (0.0, 0, 0),
        _ => {
            let (place, first) = ((f32::nearest_from(at) - 0.5) / 2.0, (at - 1) / 2);
            (place.fract(), first.min(last), (first + 1).min(last))
        }
    }
}

/// The colour planes of a picture, and how much smaller they are than it,
/// unless it is grey.
pub(super) fn chroma(picture: &Picture) -> Option<Chroma> {
    let shifts = match picture.pixel_layout() {
        PixelLayout::I400 => return None,
        PixelLayout::I420 => (1, 1),
        PixelLayout::I422 => (1, 0),
        PixelLayout::I444 => (0, 0),
    };
    let half = |side: u32, by: usize| (usize::saturating_from(side) + by) >> by;
    let size = (half(picture.width(), shifts.0), half(picture.height(), shifts.1));
    let [u, v] = [PlanarImageComponent::U, PlanarImageComponent::V]
        .map(|component| Samples::of(picture, component));
    Some(Chroma { u, v, shifts, size })
}
