use core::fmt;

#[derive(Clone, Copy, Debug)]
pub struct FieldPath<'a> {
    parent: Option<&'a FieldPath<'a>>,
    key: &'a str,
}

impl<'a> FieldPath<'a> {
    #[must_use]
    pub const fn root(key: &'a str) -> Self {
        Self { parent: None, key }
    }

    #[must_use]
    pub const fn child(&'a self, key: &'a str) -> Self {
        Self {
            parent: Some(self),
            key,
        }
    }
}

impl fmt::Display for FieldPath<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(parent) = self.parent {
            write!(formatter, "{parent}/")?;
        }
        formatter.write_str(self.key)
    }
}
