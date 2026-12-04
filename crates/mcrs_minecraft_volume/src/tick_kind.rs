use core::fmt::Debug;
use core::hash::Hash;

pub trait TickKind: Copy + Eq + Ord + Hash + Debug + Send + Sync {}

impl<T: Copy + Eq + Ord + Hash + Debug + Send + Sync> TickKind for T {}
