mod apply_attribute_edits;
mod attribute_changed;
mod attribute_edit;
mod attributes;
mod max_health;
mod mob_attributes_plugin;
mod mob_defence;

pub use attribute_changed::AttributeChanged;
pub use attribute_edit::{AttributeEdit, AttributeEditKind};
pub use attributes::{Attributes, spawn_attributes};
pub use max_health::max_health;
pub use mob_attributes_plugin::{AttributeEditPlugin, AttributeEdits, MobAttributesPlugin};
