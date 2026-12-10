use core::fmt;

impl fmt::Debug for AgreedSecret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("AgreedSecret")
            .finish_non_exhaustive()
    }
}

#[derive(Clone)]
pub struct AgreedSecret([u8; 32]);

impl AgreedSecret {
    pub(crate) const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    pub(crate) const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}
