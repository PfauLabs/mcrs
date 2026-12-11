use bevy::prelude::*;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NameTagVisibility {
    #[default]
    Shown,
    Hidden,
}
