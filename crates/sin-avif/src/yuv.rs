use re_rav1d::pixel::YUVRange;
use re_rav1d::{Picture, PixelLayout, PlanarImageComponent, Plane};
use sin_cast::{NearestFrom, SaturatingFrom};

/// How YUV turns into RGB.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Matrix {
    /// The planes are green, blue and red.
    Identity,
    /// Luma and two colour differences, by the weights of red and blue.
    Ycbcr { red: f32, blue: f32 },
}

impl Matrix {
    /// The matrix for an H.273 code; BT.601's when it is missing or not
    /// one of the usual ones, as libavif does.
    pub(super) const fn of(code: Option<u16>) -> Self {
        let (red, blue) = match code {
            Some(0) => return Self::Identity,
            Some(1) => (0.2126, 0.0722),
            Some(4) => (0.30, 0.11),
            Some(7) => (0.212, 0.087),
            Some(9 | 10) => (0.2627, 0.0593),
            _ => (0.299, 0.114),
        };
        Self::Ycbcr { red, blue }
    }

    /// Red, green and blue from 0 to 1, from samples as they were coded.
    pub(super) fn rgb(self, levels: Levels, [luma, cb, cr]: [f32; 3]) -> [f32; 3] {
        match self {
            Self::Identity => [levels.luma(cr), levels.luma(luma), levels.luma(cb)],
            Self::Ycbcr { red, blue } => {
                let (light, cb, cr) = (levels.luma(luma), levels.chroma(cb), levels.chroma(cr));
                let r = 2.0f32.mul_add((1.0 - red) * cr, light);
                let b = 2.0f32.mul_add((1.0 - blue) * cb, light);
                let g = blue.mul_add(-b, red.mul_add(-r, light)) / (1.0 - red - blue);
                [r, g, b]
            }
        }
    }
}

/// The coded range of a plane's samples.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Levels {
    /// How many bits each sample has: 8, 10 or 12.
    bits: u32,
    /// Whether the samples use every level, not only video's.
    full: bool,
}

impl Levels {
    pub(super) fn of(picture: &Picture, bits: u32) -> Self {
        Self { bits, full: picture.color_range() == YUVRange::Full }
    }

    pub(super) fn scale(self) -> f32 {
        f32::from(1u16 << (self.bits - 8))
    }

    pub(super) fn top(self) -> f32 {
        f32::from(u16::MAX >> (16 - self.bits))
    }

    /// Luma, or a plane read like it, from 0 to 1.
    pub(super) fn luma(self, sample: f32) -> f32 {
        if self.full {
            sample / self.top()
        } else {
            16.0f32.mul_add(-self.scale(), sample) / (219.0 * self.scale())
        }
    }

    /// A colour difference, from -0.5 to 0.5.
    pub(super) fn chroma(self, sample: f32) -> f32 {
        let middle = 128.0 * self.scale();
        if self.full {
            (sample - middle) / self.top()
        } else {
            (sample - middle) / (224.0 * self.scale())
        }
    }
}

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

    /// The sample at `x` across and `y` down, or nought outside the plane.
    pub(super) fn at(&self, x: usize, y: usize) -> f32 {
        let plane: &[u8] = &self.plane;
        let sample = if self.wide {
            let at = y * self.stride + 2 * x;
            plane
                .get(at..)
                .and_then(|rest| rest.first_chunk::<2>())
                .map_or(0, |&two| u16::from_ne_bytes(two))
        } else {
            plane.get(y * self.stride + x).map_or(0, |&one| u16::from(one))
        };
        f32::from(sample)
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
    /// The colour samples where luma pixel `x`, `y` is, blended from the
    /// four nearest, each sited midway between the luma pixels it covers.
    pub(super) fn at(&self, x: usize, y: usize) -> (f32, f32) {
        let (across, x0, x1) = sited(x, self.shifts.0, self.size.0);
        let (down, y0, y1) = sited(y, self.shifts.1, self.size.1);
        let blend = |plane: &Samples| {
            let top = (plane.at(x1, y0) - plane.at(x0, y0)).mul_add(across, plane.at(x0, y0));
            let bottom = (plane.at(x1, y1) - plane.at(x0, y1)).mul_add(across, plane.at(x0, y1));
            (bottom - top).mul_add(down, top)
        };
        (blend(&self.u), blend(&self.v))
    }
}

/// Where luma position `at` falls among colour samples `shift` times
/// halved and `count` long: how far past the first of the two it lies
/// between, and the two.
fn sited(at: usize, shift: usize, count: usize) -> (f32, usize, usize) {
    if shift == 0 {
        return (0.0, at, at);
    }
    let last = count.saturating_sub(1);
    let place = (f32::nearest_from(at) - 0.5) / 2.0;
    if place <= 0.0 {
        return (0.0, 0, 0);
    }
    let first = (at - 1) / 2;
    (place.fract(), first.min(last), (first + 1).min(last))
}
/// The colour planes of a picture, and how much smaller they are than it,
/// unless it is grey.
pub(super) fn chroma(picture: &Picture) -> Option<Chroma> {
    let shifts = match picture.pixel_layout() {
        PixelLayout::I400 => None,
        PixelLayout::I420 => Some((1, 1)),
        PixelLayout::I422 => Some((1, 0)),
        PixelLayout::I444 => Some((0, 0)),
    };
    let plane = |component| Samples::of(picture, component);
    let (width, height) =
        (usize::saturating_from(picture.width()), usize::saturating_from(picture.height()));
    shifts.map(|(across, down)| Chroma {
        u: plane(PlanarImageComponent::U),
        v: plane(PlanarImageComponent::V),
        shifts: (across, down),
        size: ((width + across) >> across, (height + down) >> down),
    })
}
