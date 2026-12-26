use bevy::prelude::*;

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HudVisibility {
    #[default]
    Shown,
    Hidden,
}

#[must_use]
pub fn hud_hidden(hud: Option<&HudVisibility>) -> bool {
    hud == Some(&HudVisibility::Hidden)
}
