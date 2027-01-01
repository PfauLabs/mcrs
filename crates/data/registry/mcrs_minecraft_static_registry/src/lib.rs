#![no_std]

#[cfg(feature = "std")]
extern crate std;

mod key_order;
mod static_entry;
#[cfg(feature = "std")]
mod static_registry;
mod static_registry_core;
pub use key_order::KeyOrder;
#[doc(hidden)]
pub use mcrs_minecraft_resource::ResourceLocation as __ResourceLocation;
#[doc(hidden)]
pub use mcrs_minecraft_resource::rl as __rl;
#[cfg(feature = "std")]
#[doc(hidden)]
pub use mcrs_minecraft_wire as __wire;
#[cfg(feature = "std")]
#[doc(hidden)]
pub use rustc_hash::FxHashMap as __FxHashMap;
#[cfg(feature = "std")]
#[doc(hidden)]
pub use serde as __serde;
pub use static_entry::StaticEntry;
