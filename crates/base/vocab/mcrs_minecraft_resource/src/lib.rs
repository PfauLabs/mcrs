#![no_std]

extern crate alloc;

mod id;
mod registry_key;
mod resolve_error;
mod resource_key;
mod resource_location;
mod tag_key;

pub use id::{Id, Namer, NarrowError, Resolve, Resolver, TagId};
pub use registry_key::{Registered, RegistryKey, RegistryValue};
pub use resolve_error::{MissingRef, ResolveError};
pub use resource_key::{ResourceKey, ResourceKeyBuf};
pub use resource_location::{
    DEFAULT_NAMESPACE, InvalidResourceLocation, ResourceLocation, ResourceLocationBuf, parse_parts,
};
pub use tag_key::{TagKey, TagKeyBuf};
