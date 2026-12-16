/// A camera model, trimmed and in lower case so two spellings of one model
/// match.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Camera(String);

impl Camera {
    /// The model named by `model`; none if it is blank.
    #[must_use]
    pub fn parse(model: &str) -> Option<Self> {
        let model = model.trim();
        (!model.is_empty()).then(|| Self(model.to_lowercase()))
    }

    /// The model's name, in lower case.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Whether two photos could come from one camera: true unless both name a
    /// model and the models differ.
    #[must_use]
    pub fn is_compatible(lhs: Option<&Self>, rhs: Option<&Self>) -> bool {
        lhs.zip(rhs).is_none_or(|(lhs, rhs)| lhs == rhs)
    }
}
