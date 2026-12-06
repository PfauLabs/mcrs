use core::iter;

use crate::number_range::NumberRange;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ValueCheck<P> {
    pub(crate) value: P,
    pub(crate) test: NumberRange<P>,
}

impl<P> ValueCheck<P> {
    pub(crate) fn providers(&self) -> impl Iterator<Item = &P> {
        self.test.providers().chain(iter::once(&self.value))
    }
}
