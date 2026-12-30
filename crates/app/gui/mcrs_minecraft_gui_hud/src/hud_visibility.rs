use bevy::input::common_conditions::input_just_pressed;
use bevy::prelude::*;
use mcrs_minecraft_client_session::{HudVisibility, LocalPlayer, hud_hidden};
use mcrs_minecraft_game_mode::GameMode;
use mcrs_minecraft_gui_screen::{HidesHud, ScreenStack};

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
        let toggled = match *hud {
            HudVisibility::Shown => HudVisibility::Hidden,
            HudVisibility::Hidden => HudVisibility::Shown,
        };
        hud.set_if_neq(toggled);
    }
}
