use crate::node_id::NodeId;
use core::fmt;
use core::marker::PhantomData;

pub struct ArgumentHandle<T> {
    pub(crate) node: NodeId,
    pub(crate) argument: PhantomData<fn() -> T>,
}

impl<T> ArgumentHandle<T> {
    pub const fn node(self) -> NodeId {
        self.node
    }

    #[must_use]
    pub const fn retyped<U>(self) -> ArgumentHandle<U> {
        ArgumentHandle {
            node: self.node,
            argument: PhantomData,
        }
    }
}

impl<T> Clone for ArgumentHandle<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for ArgumentHandle<T> {}

impl<T> fmt::Debug for ArgumentHandle<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("ArgumentHandle").field(&self.node).finish()
    }
}
