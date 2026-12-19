mod apply_attribute_edits;
mod attribute_changed;
mod attribute_edit;
mod attributes;
mod mob_attributes_plugin;
mod mob_defence;
mod project_motion;

pub use attribute_changed::AttributeChanged;
pub use attribute_edit::{AttributeEdit, AttributeEditKind};
pub use attributes::{Attributes, spawn_attributes};
pub use mob_attributes_plugin::{AttributeEditPlugin, AttributeEdits, MobAttributesPlugin};
