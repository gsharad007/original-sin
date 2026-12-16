#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Camera(String);

impl Camera {
    #[must_use]
    pub fn parse(model: &str) -> Option<Self> {
        let model = model.trim();
        (!model.is_empty()).then(|| Self(model.to_lowercase()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    #[must_use]
    pub fn is_compatible(lhs: Option<&Self>, rhs: Option<&Self>) -> bool {
        lhs.zip(rhs).is_none_or(|(lhs, rhs)| lhs == rhs)
    }
}
