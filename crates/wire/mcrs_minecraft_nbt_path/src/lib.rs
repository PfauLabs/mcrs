#![doc = include_str!("../README.md")]
#![no_std]

extern crate alloc;

mod nbt_path;
mod node;
mod parse;
mod selected_tag;

pub use nbt_path::{NbtPath, NbtPathOperationError, NothingFound};
pub use parse::NbtPathError;
pub use selected_tag::SelectedTag;
