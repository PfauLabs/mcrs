use std::any::Any;

pub struct Typed(Box<dyn Any + Send + Sync>);

impl Typed {
    #[must_use]
    pub fn new<N: Any + Send + Sync>(value: N) -> Self {
        Self(Box::new(value))
    }

    #[must_use]
    pub fn into_named<N: Any>(self) -> Option<N> {
        self.0.downcast::<N>().ok().map(|named| *named)
    }
}
