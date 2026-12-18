use crate::block_break::{
    DESTRUCTION_NONE, Hit, break_block, destruction, eye_position, harvest, level_event, observed,
};
use crate::break_session::{BreakSession, Crack};
use crate::dig_rate::{block_tags, dig_rate, evaluate_held_tool};
use crate::diggers::Diggers;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::system::{Query, Res, ResMut};
use mcrs_minecraft_block::definition::{BlockStateFlags, Blocks};
use mcrs_minecraft_engine_block_update::{BlockBroken, BlockSetRequest};
use mcrs_minecraft_engine_bus::{ColumnChange, OutboundPlayerPacket};
use mcrs_minecraft_engine_dimension::InDimension;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_player_state::ClientOnGround;
use mcrs_minecraft_engine_player_state::PlayerBody;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_registries::CurrentRegistries;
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
        Option<&Slots>,
        Option<&Selected>,
    )>,
    stacks: Option<Stacks>,
    registries: Option<Res<CurrentRegistries>>,
    world: WorldView,
    definitions: Option<Res<Blocks>>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut changes: MessageWriter<ColumnChange>,
    mut blocks: MessageWriter<BlockSetRequest>,
    mut broken_blocks: MessageWriter<BlockBroken>,
) {
    let Some(definitions) = definitions else {
        return;
    };
    let tags = block_tags(registries.as_deref());
    diggers.0.retain(|&player| {
        let Ok((
            &Owner(session),
            mode,
            dimension,
            transform,
            body,
            &on_ground,
            mut digging,
            slots,
            selected,
        )) = players.get_mut(player)
        else {
            return false;
        };
        let view = world
            .get(dimension.0)
            .filter(|_| mode.0 == GameMode::Survival);
        let eye = eye_position(transform.translation, body.dimensions());
        let diggable = |pos: BlockPos| -> Result<Option<(BlockStateId, f32, bool)>, Unavailable> {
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
                let tool_stats = evaluate_held_tool(
                    slots,
                    selected,
                    stacks.as_ref(),
                    &definitions,
                    state,
                    tags.as_ref(),
                );
                (
                    state,
                    dig_rate(
                        &definitions,
                        view,
                        state,
                        eye,
                        on_ground,
                        tool_stats,
                        body.attributes,
                    ),
                    tool_stats.1,
                )
            }))
        };
        if let Some(mut dig) = digging.dig.take() {
            let pos = dig.crack.pos;
            match diggable(pos) {
                Ok(Some((_, rate, _))) => {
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
                .filter(|(state, _, _)| *state == delayed.state);
            if found.is_err() {
                digging.delayed = Some(delayed);
            } else if let (Some((state, rate, tool_harvests)), Some(view)) =
                (same_block, view.as_ref())
            {
                advance(&mut delayed.crack, rate, session, &mut changes);
                if delayed.crack.dig.progress() < 1.0 {
                    digging.delayed = Some(delayed);
                } else {
                    let hit = Hit {
                        pos,
                        state,
                        breaker: session,
                        dimension: dimension.0,
                    };
                    let new_states = break_block(
                        &definitions,
                        |pos| view.block(pos).ok(),
                        &hit,
                        &mut packets,
                        &mut changes,
                        &mut blocks,
                    );
                    broken_blocks.write_batch(harvest(
                        &definitions,
                        &hit,
                        &new_states,
                        |pos| view.block(pos).ok(),
                        player,
                        tool_harvests,
                    ));
                }
            }
        }
        !digging.is_idle()
    });
}
