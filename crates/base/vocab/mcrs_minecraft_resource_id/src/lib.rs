#![doc = include_str!("../README.md")]
#![no_std]

extern crate alloc;

mod id;
mod resolve_error;

pub use id::{Id, Namer, NarrowError, Resolve, Resolver, TagId};
pub use resolve_error::{MissingRef, ResolveError};
