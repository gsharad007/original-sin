use std::num::NonZeroU32;

/// A picture's width and height, neither of them zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dimensions {
    width: NonZeroU32,
    height: NonZeroU32,
}

impl Dimensions {
    /// The shape of this width and height; none if either is zero.
    #[must_use]
    pub const fn try_new(width: u32, height: u32) -> Option<Self> {
        match (NonZeroU32::new(width), NonZeroU32::new(height)) {
            (Some(width), Some(height)) => Some(Self { width, height }),
            _ => None,
        }
    }

    /// The width in pixels.
    #[must_use]
    pub const fn width(self) -> u32 {
        self.width.get()
    }

    /// The height in pixels.
    #[must_use]
    pub const fn height(self) -> u32 {
        self.height.get()
    }

    /// How many pixels the picture holds.
    #[must_use]
    pub fn pixels(self) -> u64 {
        u64::from(self.width()) * u64::from(self.height())
    }

    /// The long side over the short, so a turned picture has the same ratio.
    #[must_use]
    pub fn aspect(self) -> AspectRatio {
        let (long, short) = (self.width().max(self.height()), self.width().min(self.height()));
        AspectRatio(u64::from(long) * 1000 / u64::from(short))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AspectRatio(u64);

impl AspectRatio {
    const TOLERANCE_PERMILLE: u64 = 10;

    pub const fn is_compatible(self, other: Self) -> bool {
        self.0.abs_diff(other.0) <= Self::TOLERANCE_PERMILLE
    }
}
