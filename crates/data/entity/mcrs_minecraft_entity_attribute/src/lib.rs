#![no_std]

#[cfg(any(feature = "std", feature = "wire"))]
extern crate std;

extern crate alloc;

mod attribute_error;
mod attribute_instances;
mod attribute_set;
#[cfg(feature = "wire")]
mod attribute_snapshot;
mod instance;
mod instance_change;
mod instance_edit;
mod instance_modifier;
mod modifier_kind;
#[cfg(feature = "wire")]
mod received_instance;
#[cfg(feature = "serde")]
mod saved_attribute;
#[cfg(feature = "serde")]
mod saved_attributes;
#[cfg(feature = "serde")]
mod saved_modifier;
#[cfg(feature = "serde")]
mod tolerant;

pub use attribute_error::AttributeError;
pub use attribute_instances::AttributeInstances;
pub use attribute_set::AttributeSet;
#[cfg(feature = "wire")]
pub use attribute_snapshot::AttributeSnapshot;
pub use instance::Instance;
pub use instance_change::InstanceChange;
pub use instance_edit::InstanceEdit;
pub use instance_modifier::InstanceModifier;
pub use modifier_kind::ModifierKind;
#[cfg(feature = "wire")]
pub use received_instance::ReceivedInstance;
#[cfg(feature = "serde")]
pub use saved_attribute::SavedAttribute;
#[cfg(feature = "serde")]
pub use saved_attributes::SavedAttributes;
#[cfg(feature = "serde")]
pub use saved_modifier::SavedModifier;
