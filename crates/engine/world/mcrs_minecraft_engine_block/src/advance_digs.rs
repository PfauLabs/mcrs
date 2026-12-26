use crate::block_break::{
    DESTRUCTION_NONE, Hit, break_block, destruction, harvest, level_event, observed,
};
use crate::break_session::{BreakSession, Crack, DelayedBreak};
use crate::dig_rate::dig_rate;
use crate::diggers::Diggers;
use crate::ingress::run_block_ingress;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::system::{Commands, In, Query, Res, ResMut};
use mcrs_minecraft_block::definition::{BlockStateFlags, Blocks};
use mcrs_minecraft_engine_block_update::{BlockBroken, BlockSetRequest};
use mcrs_minecraft_engine_bus::{ColumnChange, OutboundPlayerPacket};
use mcrs_minecraft_engine_dimension::InDimension;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_player_state::ClientOnGround;
use mcrs_minecraft_engine_player_state::PlayerBody;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_volume::{BlockVolume, Unavailable};
use mcrs_voxel::{BlockPos, BlockStateId};

const HIT_EVENT: i32 = 2019;
const FOURTH_HIT_EVENT: i32 = 2020;

pub(crate) fn any_digger(diggers: Res<Diggers>) -> bool {
    !diggers.0.is_empty()
}

fn advance(
    crack: &mut Crack,
    rate: f32,
    breaker: PlayerSession,
    changes: &mut MessageWriter<ColumnChange>,
) {
    crack.dig.advance(rate);
    let stage = crack.dig.stage();
    if stage != crack.sent_stage {
        crack.sent_stage = stage;
        changes.write(destruction(breaker, crack.pos, stage.cast_signed()));
    }
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::missed_set_if_neq,
        reason = "the dig is taken out of the component before it advances, so the take already marks the component changed"
    )
)]
pub(crate) fn advance_digs(
    mut diggers: ResMut<Diggers>,
    mut players: Query<(
        &Owner,
        &PlayerGameMode,
        &InDimension,
        &Transform,
        PlayerBody,
        &ClientOnGround,
        &mut BreakSession,
    )>,
    world: WorldView,
    definitions: Option<Res<Blocks>>,
    mut changes: MessageWriter<ColumnChange>,
    mut commands: Commands,
) {
    let Some(definitions) = definitions else {
        return;
    };
    diggers.0.retain(|&player| {
        let Ok((&Owner(session), mode, dimension, transform, body, &on_ground, mut digging)) =
            players.get_mut(player)
        else {
            return false;
        };
        let view = world
            .get(dimension.0)
            .filter(|_| mode.0 == GameMode::Survival);
        let dimensions = body.dimensions();
        let eye = dimensions.eye(transform.translation);
        let diggable = |pos: BlockPos| -> Result<Option<(BlockStateId, f32)>, Unavailable> {
            let Some(view) = view.as_ref() else {
                return Ok(None);
            };
            let state = match view.block(pos) {
                Ok(state) => state,
                Err(Unavailable::Outside) => return Ok(None),
                Err(unreadable) => return Err(unreadable),
            };
            let air = definitions
                .state(state)
                .flags
                .contains(BlockStateFlags::IS_AIR);
            Ok((!air).then(|| {
                (
                    state,
                    dig_rate(&definitions, view, state, eye, dimensions.width, on_ground),
                )
            }))
        };
        if let Some(mut dig) = digging.dig.take() {
            let pos = dig.crack.pos;
            match diggable(pos) {
                Ok(Some((_, rate))) => {
                    advance(&mut dig.crack, rate, session, &mut changes);
                    if dig.crack.dig.progress() <= 1.0 {
                        let effect = if dig.crack.dig.ticks().is_multiple_of(4) {
                            FOURTH_HIT_EVENT
                        } else {
                            HIT_EVENT
                        };
                        let face = dig.face as i32;
                        changes.write(observed(pos, level_event(effect, pos, face), None));
                    }
                    digging.dig = Some(dig);
                }
                Ok(None) => {
                    changes.write(destruction(session, pos, DESTRUCTION_NONE));
                }
                Err(_) => digging.dig = Some(dig),
            }
        }
        if let Some(mut delayed) = digging.delayed.take() {
            let pos = delayed.crack.pos;
            let found = diggable(pos);
            let same_block = found
                .ok()
                .flatten()
                .filter(|(state, _)| *state == delayed.state);
            if found.is_err() {
                digging.delayed = Some(delayed);
            } else if let Some((_, rate)) = same_block {
                advance(&mut delayed.crack, rate, session, &mut changes);
                if delayed.crack.dig.progress() < 1.0 {
                    digging.delayed = Some(delayed);
                } else {
                    commands.run_system_cached_with(break_dug_block, (player, delayed));
                }
            }
        }
        !digging.is_idle()
    });
}

fn break_dug_block(
    In((player, dug)): In<(Entity, DelayedBreak)>,
    players: Query<(&Owner, &InDimension)>,
    world: WorldView,
    definitions: Option<Res<Blocks>>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut changes: MessageWriter<ColumnChange>,
    mut requests: MessageWriter<BlockSetRequest>,
    mut broken_blocks: MessageWriter<BlockBroken>,
    mut commands: Commands,
) {
    let (Some(definitions), Ok((&Owner(breaker), &InDimension(dimension)))) =
        (definitions, players.get(player))
    else {
        return;
    };
    let hit = Hit {
        pos: dug.crack.pos,
        state: dug.state,
        breaker,
        dimension,
    };
    let Some(view) = world
        .get(dimension)
        .filter(|view| view.block(hit.pos) == Ok(hit.state))
    else {
        return;
    };
    let replaced = break_block(
        &definitions,
        &view,
        &hit,
        &mut packets,
        &mut changes,
        &mut requests,
    );
    broken_blocks.write_batch(harvest(&definitions, &hit, &replaced, player));
    if !replaced.is_empty() {
        commands.queue(run_block_ingress);
    }
}
