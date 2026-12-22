use bevy::input::common_conditions::input_just_pressed;
use bevy::prelude::*;
use mcrs_minecraft_client_session::LocalPlayer;
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_gui_screen::{HidesHud, ScreenStack};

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
        app.init_resource::<HudVisibility>().add_systems(
            Update,
            toggle_hud.run_if(
                input_just_pressed(KeyCode::F1).and_then(any_with_component::<LocalPlayer>),
            ),
        );
    }
}

#[must_use]
pub fn hud_hidden(hud: Option<&HudVisibility>) -> bool {
    hud == Some(&HudVisibility::Hidden)
}

pub(crate) fn hud_blocked(
    hud: Option<&HudVisibility>,
    hides_hud: &Query<(), With<HidesHud>>,
) -> bool {
    hud_hidden(hud) || !hides_hud.is_empty()
}

pub(crate) const fn has_survival_hud(mode: GameMode) -> bool {
    matches!(mode, GameMode::Survival | GameMode::Adventure)
}

fn toggle_hud(stack: Option<Res<ScreenStack>>, mut hud: ResMut<HudVisibility>) {
    if stack.as_deref().is_none_or(ScreenStack::is_empty) {
        hud.toggle();
    }
}
