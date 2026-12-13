#![no_std]

extern crate alloc;

mod array_serializer;
mod hash_error;
mod hash_stack;
mod node_hash;
mod node_serializer;
mod unhashable;

pub use hash_error::HashError;
pub use hash_stack::HashScratch;
pub use hash_stack::hash_stack;
pub use hash_stack::matches_hashed;
