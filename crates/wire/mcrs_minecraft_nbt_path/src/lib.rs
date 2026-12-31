#![doc = include_str!("../README.md")]
#![no_std]

extern crate alloc;

mod error;
mod nbt_path;
mod node;
mod parse;
mod selected_tag;

pub use error::NbtPathError;
pub use nbt_path::{NbtPath, NbtPathOperationError, NothingFound};
pub use selected_tag::SelectedTag;
