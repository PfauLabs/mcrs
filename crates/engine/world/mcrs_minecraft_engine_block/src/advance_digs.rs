use crate::block_break::{
    DESTRUCTION_NONE, Hit, break_block, destruction, harvest, level_event, observed,
};
use crate::break_session::{BreakSession, Crack};
use crate::digger::{Digger, main_hand_entity};
use crate::diggers::Diggers;
use crate::pending_writes::BlockWrites;
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::system::{Query, Res, ResMut};
use mcrs_minecraft_block::definition::{BlockStateFlags, Blocks};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_engine_block_update::BlockBroken;
use mcrs_minecraft_engine_bus::{ColumnChange, GameTime, OutboundPlayerPacket};
use mcrs_minecraft_engine_dimension::InDimension;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_player_state::ClientOnGround;
use mcrs_minecraft_engine_player_state::PlayerBody;
use mcrs_minecraft_engine_section::{DimensionView, WorldView};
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

fn diggable_at(
    view: Option<&DimensionView<'_>>,
    digger: &Digger<'_, '_, '_>,
    pos: BlockPos,
) -> Result<Option<(BlockStateId, f32)>, Unavailable> {
    let Some(view) = view else {
        return Ok(None);
    };
    let state = match view.block(pos) {
        Ok(state) => state,
        Err(Unavailable::Outside) => return Ok(None),
        Err(unreadable) => return Err(unreadable),
    };
    let air = digger
        .blocks
        .state(state)
        .flags
        .contains(BlockStateFlags::IS_AIR);
    Ok((!air).then(|| (state, digger.rate(view, state))))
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
    world: WorldView,
    definitions: Option<Res<Blocks>>,
    registries: Option<Res<CurrentRegistries>>,
    stacks: Option<Stacks>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut changes: MessageWriter<ColumnChange>,
    mut blocks: BlockWrites,
    mut harvests: MessageWriter<DelayedHarvest>,
    time: Res<GameTime>,
) {
    let Some(definitions) = definitions else {
        return;
    };
    let tags = registries
        .as_deref()
        .and_then(|registries| registries.tags::<Block>());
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
        let dimensions = body.dimensions();
        let digger = Digger {
            blocks: &definitions,
            tags: tags.as_ref(),
            stacks: stacks.as_ref(),
            main_hand: main_hand_entity(slots, selected),
            attributes: body.attributes,
            eye: dimensions.eye(transform.translation),
            body_width: dimensions.width,
            on_ground,
        };
        let view = world
            .get(dimension.0)
            .filter(|_| mode.0 == GameMode::Survival);
        if let Some(mut dig) = digging.dig.take() {
            let pos = dig.crack.pos;
            match diggable_at(view.as_ref(), &digger, pos) {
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
                    digging.end_at(pos, *time);
                    changes.write(destruction(session, pos, DESTRUCTION_NONE));
                }
                Err(_) => digging.dig = Some(dig),
            }
        }
        if let Some(mut delayed) = digging.delayed.take() {
            let pos = delayed.crack.pos;
            let found = diggable_at(view.as_ref(), &digger, pos);
            let same_block = found
                .ok()
                .flatten()
                .filter(|(state, _)| *state == delayed.state);
            if found.is_err() {
                digging.delayed = Some(delayed);
            } else if let (Some((state, rate)), Some(view)) = (same_block, view.as_ref()) {
                advance(&mut delayed.crack, rate, session, &mut changes);
                if delayed.crack.dig.progress() < 1.0 {
                    digging.delayed = Some(delayed);
                } else if !digger.refuses_break(mode.0) {
                    let hit = Hit {
                        pos,
                        state,
                        breaker: session,
                        dimension: dimension.0,
                    };
                    let replaced = break_block(
                        &definitions,
                        view,
                        &hit,
                        &mut packets,
                        &mut changes,
                        &mut blocks,
                    );
                    harvests.write_batch(harvest(&hit, &replaced, &digger, None, player).map(
                        |broken| DelayedHarvest {
                            broken,
                            tool: digger.main_hand,
                        },
                    ));
                }
            }
        }
        !digging.is_idle()
    });
}

#[derive(Message, Debug)]
pub(crate) struct DelayedHarvest {
    broken: BlockBroken,
    tool: Option<Entity>,
}

pub(crate) fn harvest_delayed_breaks(
    mut harvests: MessageReader<DelayedHarvest>,
    stacks: Option<Stacks>,
    mut broken_blocks: MessageWriter<BlockBroken>,
) {
    for harvest in harvests.read() {
        broken_blocks.write(BlockBroken {
            tool: harvest
                .tool
                .and_then(|stack| stacks.as_ref()?.to_value(stack)),
            ..harvest.broken.clone()
        });
    }
}
