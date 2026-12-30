#![no_std]

extern crate alloc;

mod dialog;
mod interned_names;
mod number_seed;
mod page_bound;
mod saved;
mod saved_root;
mod saved_seed;
mod saved_walk;
mod scalar;
mod shaped_value;
mod stack_key;
mod text_writer;
mod value_reader;
mod wire_writer;
mod written;

pub use dialog::{
    Action, ActionButton, AfterAction, BodyItem, BooleanInput, CommandTemplate, Confirmation,
    Description, Dialog, DialogBody, DialogList, DialogSet, DynamicAction, Input, InputKey,
    ItemBody, MultiAction, Multiline, Notice, NumberRangeInput, OptionEntry, PlainMessage,
    ServerLinks, SingleOptionInput, TextInput,
};
pub use interned_names::InternedNames;
pub use saved::Saved;
pub use saved_root::saved_root;
pub use saved_seed::MAX_NESTED_EVENTS;
pub use saved_seed::SavedSeed;
pub use saved_seed::check_dialog;
pub use saved_walk::SavedSink;
pub use saved_walk::TextPlace;
pub use saved_walk::walk_components;
pub use saved_walk::walk_saved;
pub use saved_walk::walk_stack;
pub use shaped_value::BlockPredicateFile;
pub use shaped_value::ComponentPatchFile;
pub use shaped_value::EntityComponentsFile;
pub use shaped_value::EntityPredicatesFile;
pub use shaped_value::ItemPredicateFile;
pub use shaped_value::MobEffectsFile;
pub use shaped_value::WrittenPageFile;
pub use shaped_value::read_shaped;
pub use text_writer::list_tag_members;
pub use text_writer::write_text;
pub use value_reader::read_wire;
pub use wire_writer::write_wire;
