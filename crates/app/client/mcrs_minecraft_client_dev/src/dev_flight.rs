use bevy::prelude::*;
use mcrs_minecraft_client_player::{LocalMotion, MovementInput, PlayerLoad};
use mcrs_minecraft_client_session::LocalPlayer;
use mcrs_minecraft_game_mode::{Abilities, AbilitySpeeds};
use mcrs_minecraft_motion_state::{Rotation, Transform as PhysicsTransform};

const CLIMB_BLOCKS: f64 = 80.0;
const CEILING_HEIGHT: f64 = 280.0;

#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ScriptedFlightSystems;

#[derive(Resource)]
pub struct ScriptedFlight {
    pub flying_speed: f32,
    pub turn_at: Option<f32>,
    pub turned: bool,
    pub cruise_height: Option<f64>,
}

pub(crate) fn fly_scripted(
    mut scripted: ResMut<ScriptedFlight>,
    time: Res<Time>,
    mut input: ResMut<MovementInput>,
    player: Single<
        (
            &mut PhysicsTransform,
            &mut Abilities,
            &mut AbilitySpeeds,
            &LocalMotion,
            &PlayerLoad,
        ),
        With<LocalPlayer>,
    >,
) {
    let (mut transform, mut abilities, speeds, motion, load) = player.into_inner();
    if *load != PlayerLoad::Loaded {
        return;
    }
    let cruise_height = *scripted
        .cruise_height
        .get_or_insert((transform.translation.y + CLIMB_BLOCKS).min(CEILING_HEIGHT));
    let blocked = motion.0.body.flags.horizontal_collision;
    let climbing = transform.translation.y < cruise_height;
    if let Some(turn_at) = scripted.turn_at
        && !scripted.turned
        && time.elapsed_secs() >= turn_at
    {
        scripted.turned = true;
        let rotation = transform.rotation;
        transform.rotation = Rotation::new(rotation.yaw() + 180.0, rotation.pitch());
    }
    let flying = Abilities {
        may_fly: true,
        ..*abilities
    };
    abilities.set_if_neq(flying);
    speeds
        .map_unchanged(|speeds| &mut speeds.flying)
        .set_if_neq(scripted.flying_speed);
    if !motion.0.flight0 {
        input.set_if_neq(MovementInput {
            jump: !motion.0.jump0,
            ..MovementInput::EMPTY
        });
        return;
    }
    let press_keeps_flight = motion.0.jump0 || motion.0.jump_timer == 0;
    input.set_if_neq(MovementInput {
        forward: !climbing,
        jump: (climbing || blocked) && press_keeps_flight,
        sprint: !climbing,
        ..MovementInput::EMPTY
    });
}
