mod attribute_base_table;
mod client_motion;
pub mod damage_type;
mod entity_type_data;
mod life;
pub mod spawn;
pub mod spawn_condition;
mod sprint_modifier;
pub mod variant;
pub mod villager;

pub use attribute_base_table::attribute_bases;
pub use client_motion::{ClientMotion, PreciseSync};
pub use entity_type_data::{EntityTypeData, VariantIndices};
pub use life::{Life, MobData};
pub use sprint_modifier::SPRINT_MODIFIER;
