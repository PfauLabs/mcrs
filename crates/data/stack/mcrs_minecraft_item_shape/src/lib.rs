#![no_std]

extern crate alloc;

mod holds;
mod name_lookup;
mod name_table;
mod saved;
mod saved_seed;
mod shape;
mod shape_error;
mod shape_table;
pub mod shapes;
mod tape;
mod value_reader;
mod value_ref;
mod wire_check;
mod wire_writer;

pub use holds::Holds;
pub use holds::NoComponents;
pub use holds::Typed;
pub use holds::TypedWrite;
pub use holds::Values;
pub use name_lookup::NameLookup;
pub use name_lookup::NoNames;
pub use name_table::NameTable;
pub use saved::Saved;
pub use saved_seed::SavedSeed;
pub use shape::*;
pub use shape_error::ShapeError;
pub use shape_table::ShapeTable;
pub use tape::TextTape;
pub use value_reader::read_wire;
pub use value_ref::Bounds;
pub use value_ref::Elements;
pub use value_ref::Entries;
pub use value_ref::EntryKey;
pub use value_ref::EntryRef;
pub use value_ref::EntrySet;
pub use value_ref::FieldRef;
pub use value_ref::Fields;
pub use value_ref::Ids;
pub use value_ref::Leaf;
pub use value_ref::Record;
pub use value_ref::StackRef;
pub use value_ref::ValueRef;
pub use value_ref::ValueView;
pub use wire_writer::write_wire;
