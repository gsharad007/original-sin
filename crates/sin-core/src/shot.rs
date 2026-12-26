/// How a camera was set for a photo, as its Exif says.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shot {
    /// The lens.
    pub lens: Option<String>,
    /// The sensitivity.
    pub iso: Option<u32>,
    /// The f-number.
    pub aperture: Option<f64>,
    /// How long the shutter was open, in seconds.
    pub exposure: Option<f64>,
    /// The focal length, in millimetres.
    pub focal: Option<f64>,
    /// Whether the camera was held upright, so that the photo is seen with
    /// its width and height the other way round.
    pub turned: bool,
}
