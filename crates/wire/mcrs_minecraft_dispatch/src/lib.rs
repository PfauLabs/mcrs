#![cfg_attr(not(test), deny(clippy::arithmetic_side_effects))]

mod buffered;
mod buffered_deserializer;
mod buffered_fields;
mod buffered_view;
mod chosen;
mod dispatch_error;
mod form_deserializer;
mod read;
mod tagging;

pub use buffered::Buffered;
pub use buffered_deserializer::BufferedDeserializer;
pub use buffered_fields::BufferedFields;
pub use buffered_view::{BufferedValue, BufferedView};
pub use form_deserializer::{MapFormDeserializer, SeqFormDeserializer};
pub use mcrs_minecraft_dispatch_derive::{buffered, dispatch};

#[doc(hidden)]
pub use mcrs_minecraft_resource as __resource;
#[doc(hidden)]
pub use read::{read, read_tagged};
#[doc(hidden)]
pub use tagging::{write, write_tag_last};
