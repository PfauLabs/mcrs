#![no_std]

#[cfg(feature = "wire")]
extern crate std;

mod collision_rule;
mod name_tag_visibility;
mod team_options;

pub use collision_rule::CollisionRule;
pub use name_tag_visibility::NameTagVisibility;
pub use team_options::TeamOptions;
