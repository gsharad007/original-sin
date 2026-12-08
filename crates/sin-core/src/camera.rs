#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Camera(String);

impl Camera {
    pub fn parse(model: &str) -> Option<Self> {
        let model = model.trim();
        (!model.is_empty()).then(|| Self(model.to_lowercase()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_compatible(lhs: Option<&Self>, rhs: Option<&Self>) -> bool {
        lhs.zip(rhs).is_none_or(|(lhs, rhs)| lhs == rhs)
    }
}
