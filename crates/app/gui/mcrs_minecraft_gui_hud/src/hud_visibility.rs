use bevy::prelude::*;

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct ToggleHudKeyBind(pub Option<KeyCode>);

impl Default for ToggleHudKeyBind {
    fn default() -> Self {
        Self(Some(KeyCode::F1))
    }
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HudVisibility {
    #[default]
    Shown,
    Hidden,
}

impl HudVisibility {
    fn toggle(&mut self) {
        *self = match self {
            Self::Shown => Self::Hidden,
            Self::Hidden => Self::Shown,
        };
    }
}

pub struct HudVisibilityPlugin;

impl Plugin for HudVisibilityPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<HudVisibility>()
            .init_resource::<ToggleHudKeyBind>()
            .add_systems(Update, toggle_hud.run_if(toggle_hud_key_just_pressed));
    }
}

pub(crate) fn hud_hidden(hud: Option<&HudVisibility>) -> bool {
    hud == Some(&HudVisibility::Hidden)
}

fn toggle_hud_key_just_pressed(
    keys: Res<ButtonInput<KeyCode>>,
    bind: Option<Res<ToggleHudKeyBind>>,
) -> bool {
    bind.map_or(Some(KeyCode::F1), |bind| bind.0)
        .is_some_and(|code| keys.just_pressed(code))
}

fn toggle_hud(mut hud: ResMut<HudVisibility>) {
    hud.toggle();
}
