#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Origin {
    id: String,
    known: bool,
}

impl Origin {
    #[must_use]
    pub fn new(id: impl Into<String>, known: bool) -> Self {
        Self {
            id: id.into(),
            known,
        }
    }

    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    #[must_use]
    pub fn known(&self) -> bool {
        self.known
    }
}
