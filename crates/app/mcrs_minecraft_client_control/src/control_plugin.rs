use bevy_app::prelude::*;
use bevy_ecs::prelude::*;
use bevy_input::InputSystems;
use mcrs_minecraft_client_player::LocalPlayerTick;
use mcrs_minecraft_client_session::world_ticks_run;
use mcrs_minecraft_client_world::hotbar_sync::ApplySelectedSlot;

use crate::control;
use crate::control::Control;

pub struct ControlPlugin;

impl Plugin for ControlPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            FixedUpdate,
            control::serve
                .before(ApplySelectedSlot)
                .before(LocalPlayerTick)
                .run_if(resource_exists::<Control>),
        )
        .add_systems(
            RunFixedMainLoop,
            control::serve
                .in_set(RunFixedMainLoopSystems::BeforeFixedMainLoop)
                .before(ApplySelectedSlot)
                .run_if(resource_exists::<Control>.and_then(not(world_ticks_run))),
        )
        .add_systems(
            PreUpdate,
            control::inject
                .before(InputSystems)
                .run_if(control::has_input),
        );
    }
}
