use bevy::math::DVec3;
use bevy::prelude::*;
use mcrs_minecraft_collision_query::{NoBodies, Scratch, View};
use mcrs_minecraft_damage::Vitals;
use mcrs_minecraft_engine_entity::{Transform as PhysicsTransform, Velocity};
use mcrs_minecraft_entity_tick::BlockAction;
use mcrs_minecraft_entity_tick::Side;
use mcrs_minecraft_entity_visual::{Motion as VisualMotion, PlayerPoseTicks, SyncedData};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_motion_state::Orientation;
use mcrs_minecraft_player_tick::Keys;
use mcrs_minecraft_player_tick::PlayerFacts;
use mcrs_minecraft_player_tick::PlayerInput;
use mcrs_minecraft_player_tick::tick_player;

use mcrs_minecraft_client_column_cache::{ClientBlocks, ColumnStore};
use mcrs_minecraft_client_player::{LocalMotion, MovementInput, Sprint};
use mcrs_minecraft_client_session::{ClientPhysicsTables, Player};
use mcrs_minecraft_client_world::scripted_input::ScriptedInput;

#[derive(Default)]
pub(crate) struct WalkBuffers {
    scratch: Scratch,
    actions: Vec<BlockAction>,
}

pub(crate) fn walk(
    input: Res<MovementInput>,
    scripted: Res<ScriptedInput>,
    columns: Res<ColumnStore>,
    tables: Res<ClientPhysicsTables>,
    mut buffers: Local<WalkBuffers>,
    player: Single<
        (
            &mut LocalMotion,
            &mut PhysicsTransform,
            &mut Velocity,
            &mut Sprint,
            Option<&PlayerGameMode>,
            &mut SyncedData,
            Option<&Vitals>,
            Option<&mut VisualMotion>,
            Option<&mut PlayerPoseTicks>,
        ),
        With<Player>,
    >,
) {
    let (
        mut motion,
        mut transform,
        mut velocity,
        mut sprint,
        game_mode,
        mut synced,
        vitals,
        visual_motion,
        pose_ticks,
    ) = player.into_inner();
    let tables = tables.tables();
    let world = ClientBlocks::new(&*columns, tables);
    let player_input = PlayerInput {
        keys: keys(held(input.or(scripted.movement), vitals)),
        rotation: Orientation::facing(transform.rotation.yaw(), transform.rotation.pitch()),
        facts: PlayerFacts {
            spectator: game_mode.is_some_and(|mode| mode.0 == GameMode::Spectator),
            sleeping: synced.sleeping_position.is_some(),
            fall_flying: synced.is_fall_flying(),
            spin_attack: synced.is_spin_attacking(),
            ..PlayerFacts::default()
        },
        push: DVec3::ZERO,
    };
    let start = motion.0;
    let mut next = start;
    let WalkBuffers { scratch, actions } = &mut *buffers;
    tick_player(
        View::new(&world, &NoBodies, tables),
        Side::OwnClient,
        &start,
        &player_input,
        &mut next,
        actions,
        scratch,
    );
    actions.clear();
    motion.set_if_neq(LocalMotion(next));
    if transform.translation != next.body.position {
        transform.translation = next.body.position;
    }
    if velocity.0 != next.body.velocity {
        velocity.0 = next.body.velocity;
    }
    sprint.set_if_neq(Sprint {
        active: next.sprint0,
    });
    if synced.pose != next.pose
        || synced.is_swimming() != next.swimming
        || synced.is_sprinting() != next.sprint0
    {
        synced.pose = next.pose;
        synced.set_swimming(next.swimming);
        synced.set_sprinting(next.sprint0);
    }
    if let Some(mut visual_motion) = visual_motion
        && visual_motion.in_water != next.body.in_water
    {
        visual_motion.in_water = next.body.in_water;
    }
    if let Some(mut pose_ticks) = pose_ticks
        && (pose_ticks.swim_amount.to_bits() != next.swim_amount.to_bits()
            || pose_ticks.previous_swim_amount.to_bits() != next.prev_swim_amount.to_bits())
    {
        pose_ticks.swim_amount = next.swim_amount;
        pose_ticks.previous_swim_amount = next.prev_swim_amount;
    }
}

fn held(input: MovementInput, vitals: Option<&Vitals>) -> MovementInput {
    if vitals.is_none_or(Vitals::has_health) {
        return input;
    }
    MovementInput {
        shift: input.shift,
        sprint: input.sprint,
        ..MovementInput::EMPTY
    }
}

fn keys(input: MovementInput) -> Keys {
    Keys {
        forward: input.forward,
        back: input.backward,
        left: input.left,
        right: input.right,
        jump: input.jump,
        shift: input.shift,
        sprint: input.sprint,
        auto_jump: false,
    }
}
