pub mod attribute_id;

mod attribute_map;
mod attribute_table;
mod attribute_value;
mod color;
mod fixed_text;
mod kind;
mod mob_spawns;
mod operation;
mod read_error;
mod value;
mod value_text;

pub use attribute_map::{AttributeError, ModifierEntry, ModifierMap, read_argument};
pub use attribute_table::{HeapAttribute, PlainAttribute, info};
pub use attribute_value::{
    AttributeValue, Interpolation, PlainValue, default_plain, default_value, read_float,
};
pub use color::{argb_hex, rgb_hex};
pub use kind::{AttributeInfo, AttributeType};
pub use mob_spawns::{MobSpawnSettings, SpawnCost};
pub use operation::{Argument, ArgumentKind, PlainArgument};
pub use read_error::AttributeReadError;
pub use value::*;
pub use value_text::{ArgumentText, ModifierText, ValueText};
