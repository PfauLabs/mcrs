#![cfg_attr(not(test), deny(clippy::arithmetic_side_effects))]

mod choice;
mod chosen;
mod data_kind;
mod data_value;
mod data_value_ref;
mod fields;
mod held;
mod held_struct;
mod json;
mod node;
mod open_entry;
mod read_error;
mod reader;
mod source;
mod tagging;

pub use data_kind::DataKind;
pub use data_value::DataValue;
pub use data_value_ref::DataValueRef;
pub use held::{Held, ReadHeld, read_held};
pub use json::{FreeNbt, free_nbt};
pub use mcrs_minecraft_data_value_derive::data_value;
pub use open_entry::OpenEntry;
pub use read_error::ReadError;

#[doc(hidden)]
pub use choice::{Lookup, of_registry, tagged, untagged};
#[doc(hidden)]
pub use held_struct::{DeclaresFields, HeldStruct};
#[doc(hidden)]
pub use mcrs_minecraft_resource as __resource;
#[doc(hidden)]
pub use open_entry::open_entry;
#[doc(hidden)]
pub use tagging::{write, write_tag_last};
