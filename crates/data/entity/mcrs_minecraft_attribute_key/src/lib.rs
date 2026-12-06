#![no_std]

#[cfg(any(feature = "std", feature = "wire"))]
extern crate std;

extern crate alloc;

mod attribute_bases;
mod attribute_definition;
mod attribute_id;
#[rustfmt::skip]
pub mod attribute_keys;
mod attribute_mask;
mod attribute_modifier;
mod fold;
mod home_slot;
mod modifier;
mod modifier_operation;
#[rustfmt::skip]
pub mod registry_keys;
mod unknown_attribute;
mod unknown_operation;
mod value_range;

pub use attribute_bases::AttributeBases;
pub use attribute_bases::TypeBase;
pub use attribute_definition::AttributeDefinition;
pub use attribute_id::AttributeId;
pub use attribute_mask::AttributeMask;
pub use attribute_modifier::AttributeModifier;
pub use fold::fold;
pub use home_slot::HomeSlot;
pub use modifier::Modifier;
pub use modifier_operation::ModifierOperation;
pub use unknown_attribute::UnknownAttribute;
pub use unknown_operation::UnknownOperation;
pub use value_range::ValueRange;
