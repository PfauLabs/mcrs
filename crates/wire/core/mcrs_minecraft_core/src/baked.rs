use std::ops::Deref;
use std::sync::Arc;

#[cfg(feature = "bevy")]
use bevy_ecs::resource::Resource;

#[derive(Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "bevy", derive(Resource))]
pub struct Baked<T: Send + Sync + 'static>(Arc<T>);

impl<T: Send + Sync + 'static> Baked<T> {
    pub fn new(table: T) -> Self {
        Self(Arc::new(table))
    }
}

impl<T: Clone + Send + Sync + 'static> Baked<T> {
    pub fn own(&mut self) -> &mut T {
        Arc::make_mut(&mut self.0)
    }
}

impl<T: Send + Sync + 'static> Deref for Baked<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

impl<T: Send + Sync + 'static> Clone for Baked<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}
