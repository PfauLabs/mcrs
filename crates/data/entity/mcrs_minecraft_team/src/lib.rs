#![no_std]

#[cfg(feature = "wire")]
extern crate std;

mod collision_rule;
mod name_tag_visibility;
#[cfg(feature = "wire")]
mod team_action;
mod team_options;
#[cfg(feature = "wire")]
mod team_settings;

pub use collision_rule::CollisionRule;
pub use name_tag_visibility::NameTagVisibility;
#[cfg(feature = "wire")]
pub use team_action::TeamAction;
pub use team_options::TeamOptions;
#[cfg(feature = "wire")]
pub use team_settings::TeamSettings;
