use bevy::math::DVec3;
use bevy::prelude::*;
use mcrs_minecraft_client_connection::PlayConnection;
use mcrs_minecraft_client_session::JoinedGame;
use mcrs_minecraft_collision_query::{NoEntities, Scratch, View};
use mcrs_minecraft_engine_entity::{Transform as PhysicsTransform, Velocity};
use mcrs_minecraft_engine_health::Health;
use mcrs_minecraft_entity_tick::BlockAction;
use mcrs_minecraft_entity_tick::Side;
use mcrs_minecraft_entity_value::{FallFlying, SleepingPosition, SpinAttacking};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_player_motion_state::MoveRules;
use mcrs_minecraft_player_tick::Keys;
use mcrs_minecraft_player_tick::PlayerFacts;
use mcrs_minecraft_player_tick::PlayerInput;
use mcrs_minecraft_player_tick::tick_player;
use mcrs_minecraft_protocol::WritePacket;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundPlayerAbilities;

use mcrs_minecraft_client_column_cache::{ClientBlocks, ColumnStore};
use mcrs_minecraft_client_player::{LocalMotion, MovementInput, Sprint};
use mcrs_minecraft_client_session::{ClientPhysicsTables, LocalPlayer};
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
            Option<&FallFlying>,
            Option<&SleepingPosition>,
            Option<&SpinAttacking>,
            Option<&Health>,
            Option<&MoveRules>,
        ),
        With<LocalPlayer>,
    >,
    connection: Option<Single<PlayConnection, With<JoinedGame>>>,
) {
    let (
        mut motion,
        mut transform,
        mut velocity,
        mut sprint,
        game_mode,
        fall_flying,
        sleeping,
        spinning,
        health,
        rules,
    ) = player.into_inner();
    let tables = tables.tables();
    let world = ClientBlocks::new(&*columns, tables);
    let player_input = PlayerInput {
        keys: keys(held(input.or(scripted.movement), health)),
        rotation: OrientationState::facing(transform.rotation.yaw(), transform.rotation.pitch()),
        facts: PlayerFacts {
            spectator: game_mode.is_some_and(|mode| mode.0 == GameMode::Spectator),
            sleeping: sleeping.is_some_and(|position| position.0.is_some()),
            fall_flying: fall_flying.is_some_and(|flying| flying.0),
            spin_attack: spinning.is_some_and(|spinning| spinning.0),
            ..PlayerFacts::default()
        },
        push: DVec3::ZERO,
        rules: rules.copied().unwrap_or_default(),
    };
    let start = motion.0;
    let mut next = start;
    let WalkBuffers { scratch, actions } = &mut *buffers;
    let ticked = tick_player(
        View::new(&world, &NoEntities, tables),
        Side::OwnClient,
        &start,
        &player_input,
        &mut next,
        actions,
        scratch,
    );
    actions.clear();
    if let Some(mut connection) = connection.and_then(|connection| connection.into_inner().writer())
    {
        let mut told = start.flight0;
        for flying in [ticked.flight1, next.flight0] {
            if flying != told {
                connection.write_packet(&ServerboundPlayerAbilities { flying });
                told = flying;
            }
        }
    }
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
}

fn held(input: MovementInput, health: Option<&Health>) -> MovementInput {
    if health.is_none_or(Health::has_health) {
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
