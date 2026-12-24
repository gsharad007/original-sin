use std::hash::{Hash, Hasher};

/// A camera model, trimmed. Two spellings of one model, which differ only
/// in case, match.
#[derive(Clone, Debug)]
pub struct Camera {
    /// As the camera spells it.
    name: String,
    /// In lower case, to compare.
    folded: String,
}

impl Camera {
    /// The model named by `model`; none if it is blank.
    #[must_use]
    pub fn parse(model: &str) -> Option<Self> {
        let name = model.trim();
        let folded = lower(name).collect();
        (!name.is_empty()).then(|| Self { name: name.to_owned(), folded })
    }

    /// The model's name, in lower case.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.folded
    }

    /// The model's name as the camera spells it, to show.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Whether this is the model of that name, in any case.
    #[must_use]
    pub fn is_named(&self, name: &str) -> bool {
        lower(name).eq(self.folded.chars())
    }

    /// Whether two photos could come from one camera: true unless both name a
    /// model and the models differ.
    #[must_use]
    pub fn is_compatible(lhs: Option<&Self>, rhs: Option<&Self>) -> bool {
        lhs.zip(rhs).is_none_or(|(lhs, rhs)| lhs == rhs)
    }
}

fn lower(name: &str) -> impl Iterator<Item = char> {
    name.chars().flat_map(char::to_lowercase)
}

impl PartialEq for Camera {
    fn eq(&self, other: &Self) -> bool {
        self.folded == other.folded
    }
}

impl Eq for Camera {}

impl Hash for Camera {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.folded.hash(state);
    }
}
