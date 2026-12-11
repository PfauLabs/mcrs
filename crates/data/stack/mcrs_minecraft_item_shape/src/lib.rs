#![no_std]

extern crate alloc;

mod holds;
mod name_lookup;
mod name_table;
mod shape;
mod shape_error;
mod shape_table;
pub mod shapes;
pub mod tape;
mod value_ref;
mod wire_check;

pub use holds::Holds;
pub use holds::NoComponents;
pub use holds::Typed;
pub use holds::TypedWrite;
pub use holds::Values;
pub use name_lookup::NameLookup;
pub use name_lookup::NoNames;
pub use name_lookup::is_air;
pub use name_table::NameTable;
pub use shape::*;
pub use shape_error::ShapeError;
pub use shape_error::ShapeFault;
pub use shape_table::ShapeTable;
pub use value_ref::Bounds;
pub use value_ref::Earlier;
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
pub use value_ref::ValueSplit;
pub use value_ref::ValueView;
pub use value_ref::read_var_int;
pub use value_ref::split_compound;
pub use value_ref::split_nbt;
