#![doc = include_str!("../README.md")]
#![no_std]

extern crate alloc;

mod enabled_features;
mod registry_key;
mod resource_key;
mod resource_location;
mod tag_key;
mod unknown_entry;

pub use enabled_features::EnabledFeatures;
pub use registry_key::{Registered, RegistryKey, RegistryValue};
pub use resource_key::{ResourceKey, ResourceKeyBuf};
pub use resource_location::{
    DEFAULT_NAMESPACE, InvalidResourceLocation, ResourceLocation, ResourceLocationBuf,
    StaticLocationError,
};
pub use tag_key::{TagKey, TagKeyBuf};
pub use unknown_entry::unknown_entry;
