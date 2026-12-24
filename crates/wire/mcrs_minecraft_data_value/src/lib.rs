#![cfg_attr(not(test), deny(clippy::arithmetic_side_effects))]

mod chosen;
mod data_kind;
mod data_value;
mod data_value_deserializer;
mod data_value_ref;
mod declares_fields;
mod fields;
mod held_struct;
mod json;
mod node;
mod read_error;
mod reader;
mod rest;
mod tagging;

pub use data_kind::DataKind;
pub use data_value::DataValue;
pub use data_value_ref::DataValueRef;
pub use mcrs_minecraft_data_value_derive::data_value;

#[doc(hidden)]
pub use chosen::{by_index, by_registry, by_tag};
#[doc(hidden)]
pub use declares_fields::DeclaresFields;
#[doc(hidden)]
pub use held_struct::HeldStruct;
#[doc(hidden)]
pub use mcrs_minecraft_resource as __resource;
#[doc(hidden)]
pub use read_error::ReadError;
#[doc(hidden)]
pub use tagging::{write, write_tag_last};
