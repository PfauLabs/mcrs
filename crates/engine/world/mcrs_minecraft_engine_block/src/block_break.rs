use crate::break_session::{ActiveDig, BreakSession, Crack, DelayedBreak};
use crate::digger::{Digger, main_hand_entity};
use crate::diggers::Diggers;
use crate::pending_writes::BlockWrites;
use crate::use_item_on_request::UseItemOnRequest;
use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::system::{Commands, Local, Query, Res, ResMut};
use bevy_math::{DVec3, IVec3};
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_block::block_schema::PropertyValue;
use mcrs_minecraft_block::definition::{BlockDefinitions, BlockStateFlags, Blocks, FluidState};
use mcrs_minecraft_block_break::{Dig, Finish};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_core::{BlockStateNumber, Direction};
use mcrs_minecraft_engine_block_update::{BlockBroken, BlockSetRequest};
use mcrs_minecraft_engine_bus::{
    BlockActionAck, ColumnAudience, ColumnChange, DisconnectCause, GameTime, OutboundPlayerPacket,
    PacketPayload, disconnect, to,
};
use mcrs_minecraft_engine_dimension::InDimension;
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_item::Stacks;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_player_state::ClientOnGround;
use mcrs_minecraft_engine_player_state::PlayerBody;
use mcrs_minecraft_engine_player_state::UnloadedClient;
use mcrs_minecraft_engine_player_state::player_network_id;
use mcrs_minecraft_engine_section::{DimensionView, WorldView};
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_engine_slots::{Selected, Slots};
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundBlockDestruction, ClientboundBlockUpdate, ClientboundLevelEvent,
};
use mcrs_minecraft_protocol_field::player::PlayerAction;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundPlayerAction;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_volume::{Unavailable, Volume};
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos};
use rustc_hash::FxHashMap;
use smallvec::SmallVec;

const BREAK_EVENT: i32 = 2001;
const HIGHEST_STAYING_LEVEL: i32 = 8;
pub(crate) const DESTRUCTION_NONE: i8 = -1;

#[derive(Message, EntityEvent, Clone, Copy, Debug)]
pub struct BlockActionRequest {
    pub action: PlayerAction,
    pub block_pos: BlockPos,
    pub face: Direction,
    #[event_target]
    pub entity: Entity,
    pub sequence: VarInt,
}

pub(crate) fn send_acks(
    mut requests: MessageReader<BlockActionRequest>,
    mut uses: MessageReader<UseItemOnRequest>,
    owners: Query<&Owner>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut acks: MessageWriter<BlockActionAck>,
    mut highest: Local<FxHashMap<PlayerSession, i32>>,
) {
    let sequences = (requests
        .read()
        .map(|request| (request.entity, request.sequence)))
    .chain(
        uses.read()
            .map(|request| (request.entity, request.sequence)),
    );
    for (entity, sequence) in sequences {
        let Ok(&Owner(session)) = owners.get(entity) else {
            continue;
        };
        let value = sequence.0;
        if value < 0 {
            packets.write(disconnect(
                session,
                DisconnectCause::MalformedPacket,
                Text::translate("disconnect.packetError", vec![]),
            ));
            continue;
        }
        highest
            .entry(session)
            .and_modify(|current| *current = (*current).max(value))
            .or_insert(value);
    }
    acks.write_batch(
        highest
            .drain()
            .map(|(session, sequence)| BlockActionAck { session, sequence }),
    );
}

#[must_use]
pub fn reach(attributes: Option<&AttributeInstances>) -> Option<f64> {
    let range = match attributes {
        Some(attributes) => attributes.value(Attribute::BlockInteractionRange)?,
        None => {
            AttributeInstances::new(mcrs_minecraft_entity::attribute_bases(EntityType::Player)?)
                .value(Attribute::BlockInteractionRange)?
        }
    };
    Some(range + 1.0)
}

pub fn in_reach(eye: DVec3, block: BlockPos, limit: f64) -> bool {
    let min = block.as_dvec3();
    let max = min + DVec3::ONE;
    let nearest = eye.clamp(min, max);

    eye.distance_squared(nearest) < limit * limit
}

pub(crate) fn observed(
    pos: BlockPos,
    payload: PacketPayload,
    except: Option<PlayerSession>,
) -> ColumnChange {
    ColumnChange {
        column: ColumnPos::from(pos),
        payload,
        audience: ColumnAudience::Holders { except, near: None },
    }
}

pub(crate) fn destruction(breaker: PlayerSession, pos: BlockPos, progress: i8) -> ColumnChange {
    observed(
        pos,
        PacketPayload::BlockDestruction(ClientboundBlockDestruction {
            id: VarInt(player_network_id(breaker)),
            pos,
            progress,
        }),
        Some(breaker),
    )
}

fn remove_cracks(
    changes: &mut MessageWriter<ColumnChange>,
    breaker: PlayerSession,
    dig: Option<ActiveDig>,
    pos: BlockPos,
) {
    if let Some(dig) = dig.filter(|dig| dig.crack.pos != pos) {
        changes.write(destruction(breaker, dig.crack.pos, DESTRUCTION_NONE));
    }
    changes.write(destruction(breaker, pos, DESTRUCTION_NONE));
}

#[must_use]
pub fn block_state(pos: BlockPos, state: BlockStateId) -> PacketPayload {
    PacketPayload::BlockUpdate(ClientboundBlockUpdate {
        block_pos: pos,
        block_state_id: BlockStateNumber(state.number()),
    })
}

struct OtherPart {
    pos: BlockPos,
    hit_is_main: bool,
}

fn other_part(blocks: &BlockDefinitions, state: BlockStateId, pos: BlockPos) -> Option<OtherPart> {
    let entry = blocks.owner(state)?;
    let text = |property: &str| match entry.value_of(state, property) {
        Some(PropertyValue::Str(value)) => Some(value.as_ref()),
        _ => None,
    };
    let facing = || {
        Direction::ALL
            .into_iter()
            .find(|direction| Some(direction.name()) == text("facing"))
            .map(|direction| direction.normal())
    };
    let (pos, hit_is_main) = match (text("half"), text("part")) {
        (Some("upper"), _) => (pos - IVec3::Y, true),
        (Some("lower"), _) => (pos + IVec3::Y, false),
        (_, Some("foot")) => (pos + facing()?, true),
        (_, Some("head")) => (pos - facing()?, false),
        _ => return None,
    };
    Some(OtherPart { pos, hit_is_main })
}

fn paired_part(
    block_at: impl Fn(BlockPos) -> Option<BlockStateId>,
    blocks: &BlockDefinitions,
    hit: BlockStateId,
    pos: BlockPos,
) -> Option<(OtherPart, BlockStateId)> {
    let other = other_part(blocks, hit, pos)?;
    let state = block_at(other.pos)?;
    let answers = other_part(blocks, state, other.pos)?.pos == pos;
    let same = blocks.block_index(state) == blocks.block_index(hit);
    (answers && same).then_some((other, state))
}

pub(crate) fn level_event(effect: i32, pos: BlockPos, effect_data: i32) -> PacketPayload {
    PacketPayload::LevelEvent(ClientboundLevelEvent {
        effect,
        pos,
        effect_data,
        global: false,
    })
}

fn break_event(pos: BlockPos, state: BlockStateId) -> PacketPayload {
    level_event(BREAK_EVENT, pos, i32::from(state.number()))
}

fn state_after_break(blocks: &BlockDefinitions, old: BlockStateId) -> Option<BlockStateId> {
    let owner = blocks.block_index(old);
    if owner == Some(Block::Water.id()) || owner == Some(Block::Lava.id()) {
        let entry = blocks.owner(old)?;
        return match entry.value_of(old, FluidState::LEVEL) {
            Some(PropertyValue::Int(level)) if *level > HIGHEST_STAYING_LEVEL => entry.with(
                old,
                FluidState::LEVEL,
                &PropertyValue::Int(HIGHEST_STAYING_LEVEL),
            ),
            _ => None,
        };
    }
    Some(match blocks.state(old).fluid {
        Some(fluid) if fluid.fluid == Fluid::Water.id() => {
            blocks.default_state_of(Block::Water.id())
        }
        _ => BlockStateId::AIR,
    })
}

pub(crate) struct Hit {
    pub(crate) pos: BlockPos,
    pub(crate) state: BlockStateId,
    pub(crate) breaker: PlayerSession,
    pub(crate) dimension: Entity,
}

#[derive(Clone, Copy)]
pub(crate) struct Replaced {
    pub pos: BlockPos,
    pub old: BlockStateId,
    pub new: BlockStateId,
}

pub(crate) fn break_block(
    definitions: &BlockDefinitions,
    view: &DimensionView<'_>,
    hit: &Hit,
    packets: &mut MessageWriter<OutboundPlayerPacket>,
    changes: &mut MessageWriter<ColumnChange>,
    blocks: &mut BlockWrites,
) -> SmallVec<[Replaced; 2]> {
    let mut replaced = SmallVec::new();
    let hit_part = (hit.pos, hit.state);
    let mut events: SmallVec<[(BlockPos, BlockStateId); 3]> = SmallVec::new();
    events.push(hit_part);
    let mut changed: SmallVec<[(BlockPos, BlockStateId); 2]> = SmallVec::new();
    changed.push(hit_part);

    if let Some((other, other_state)) = paired_part(
        |pos| blocks.block(view, pos).ok(),
        definitions,
        hit.state,
        hit.pos,
    ) {
        events.push((other.pos, other_state));
        let at = usize::from(!other.hit_is_main);
        changed.insert(at, (other.pos, other_state));
        if other.hit_is_main {
            events.push(hit_part);
        }
        let main = if other.hit_is_main {
            hit_part
        } else {
            (other.pos, other_state)
        };
        packets.write(to(hit.breaker, break_event(main.0, main.1)));
    }

    for (pos, state) in events {
        changes.write(observed(pos, break_event(pos, state), Some(hit.breaker)));
    }
    for (pos, state) in changed {
        if let Some(new_state) = state_after_break(definitions, state) {
            replaced.push(Replaced {
                pos,
                old: state,
                new: new_state,
            });
            blocks.write(BlockSetRequest::set(hit.dimension, pos, new_state));
        }
    }
    replaced
}

pub(crate) fn harvest(
    hit: &Hit,
    replaced: &[Replaced],
    digger: &Digger<'_, '_, '_>,
    tool: Option<ItemStack>,
    player: Entity,
) -> Option<BlockBroken> {
    let left = replaced.iter().find(|part| part.pos == hit.pos)?.new;
    let other = replaced
        .iter()
        .find(|part| part.pos != hit.pos)
        .map(|part| (part.pos, part.old));
    Some(BlockBroken {
        at: hit.pos,
        state: hit.state,
        left,
        other,
        harvests: digger.harvests(hit.state),
        tool,
        breaker: player,
    })
}

#[expect(
    clippy::too_many_lines,
    reason = "the checks of one request run in the order that the specification states"
)]
pub(crate) fn break_requested_block(
    requested: On<BlockActionRequest>,
    mut players: Query<(
        &Owner,
        &PlayerGameMode,
        PlayerBody,
        &InDimension,
        &Transform,
        &ClientOnGround,
        &mut BreakSession,
        Option<&Slots>,
        Option<&Selected>,
    )>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut changes: MessageWriter<ColumnChange>,
    world: WorldView,
    definitions: Option<Res<Blocks>>,
    registries: Option<Res<CurrentRegistries>>,
    stacks: Option<Stacks>,
    mut blocks: BlockWrites,
    mut broken_blocks: MessageWriter<BlockBroken>,
    mut diggers: ResMut<Diggers>,
    time: Res<GameTime>,
) {
    let Some(definitions) = definitions else {
        return;
    };
    let request = requested.event();
    let Ok((
        &Owner(session),
        mode,
        body,
        dimension,
        transform,
        &on_ground,
        mut digging,
        slots,
        selected,
    )) = players.get_mut(request.entity)
    else {
        return;
    };
    let tags = registries
        .as_deref()
        .and_then(|registries| registries.tags::<Block>());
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
    let pos = request.block_pos;
    let limit = reach(body.attributes.map(Attributes::instances));
    if !limit.is_some_and(|limit| in_reach(digger.eye, pos, limit)) {
        let aborts = request.action == PlayerAction::AbortDestroyBlock;
        if mode.0 == GameMode::Survival && aborts && digging.dig.is_some() {
            remove_cracks(&mut changes, session, digging.end_dig(*time), pos);
        }
        return;
    }
    let Some(view) = world.get(dimension.0) else {
        return;
    };
    let void_air = definitions.default_state_of(Block::VoidAir.id());
    if pos.y > view.bounds().max.y {
        packets.write(to(session, block_state(pos, void_air)));
        return;
    }
    match (mode.0, request.action) {
        (_, PlayerAction::StartDestroyBlock)
        | (GameMode::Survival, PlayerAction::StopDestroyBlock) => {}
        (GameMode::Creative | GameMode::Survival, PlayerAction::AbortDestroyBlock) => {
            remove_cracks(&mut changes, session, digging.end_dig(*time), pos);
            return;
        }
        (GameMode::Survival, PlayerAction::ChangeDestroyDirection) => {
            if let Some(dig) = digging.dig.as_mut() {
                dig.face = request.face;
            }
            return;
        }
        _ => return,
    }

    let (old_state, inside) = match blocks.block(&view, pos) {
        Ok(state) => (state, true),
        Err(Unavailable::Outside) => (void_air, false),
        Err(error @ (Unavailable::Unloaded | Unavailable::Foreign)) => {
            tracing::debug!(?pos, "dig request on an unavailable block: {error}");
            return;
        }
    };
    match mode.0 {
        GameMode::Creative => {}
        GameMode::Adventure | GameMode::Spectator => {
            packets.write(to(session, block_state(pos, old_state)));
            return;
        }
        GameMode::Survival => {
            let air = definitions
                .state(old_state)
                .flags
                .contains(BlockStateFlags::IS_AIR);
            let rate = digger.rate(&view, old_state);
            if request.action == PlayerAction::StartDestroyBlock {
                if air || rate < 1.0 {
                    if let Some(replaced) = digging.dig
                        && let Ok(state) = blocks.block(&view, replaced.crack.pos)
                    {
                        packets.write(to(session, block_state(replaced.crack.pos, state)));
                    }
                    let dig = Dig::start(rate);
                    let sent_stage = dig.stage();
                    digging.dig = Some(ActiveDig {
                        crack: Crack {
                            pos,
                            dig,
                            sent_stage,
                        },
                        face: request.face,
                    });
                    changes.write(destruction(session, pos, sent_stage.cast_signed()));
                    diggers.add(request.entity);
                    return;
                }
            } else {
                let Some(crack) = digging.crack_at(pos, rate, *time).filter(|_| !air) else {
                    return;
                };
                match crack.dig.finish(rate) {
                    Finish::Break => {
                        digging.end_at(pos, *time);
                        changes.write(destruction(session, pos, DESTRUCTION_NONE));
                    }
                    Finish::DelayedBreak if digging.delayed.is_none() => {
                        digging.end_at(pos, *time);
                        digging.delayed = Some(DelayedBreak {
                            crack,
                            state: old_state,
                        });
                        diggers.add(request.entity);
                        return;
                    }
                    Finish::DelayedBreak | Finish::Stay => return,
                }
            }
        }
    }
    if digger.refuses_break(mode.0) {
        packets.write(to(session, block_state(pos, old_state)));
        return;
    }
    if !inside {
        changes.write(observed(pos, break_event(pos, old_state), Some(session)));
        return;
    }
    let hit = Hit {
        pos,
        state: old_state,
        breaker: session,
        dimension: dimension.0,
    };
    let replaced = break_block(
        &definitions,
        &view,
        &hit,
        &mut packets,
        &mut changes,
        &mut blocks,
    );
    if mode.0 == GameMode::Survival {
        broken_blocks.write_batch(harvest(
            &hit,
            &replaced,
            &digger,
            digger.tool(),
            request.entity,
        ));
    }
}

pub(crate) fn handle_player_action(
    on: On<Received<ServerboundPlayerAction>>,
    players: Query<(), With<UnloadedClient>>,
    mut writer: MessageWriter<BlockActionRequest>,
    mut commands: Commands,
) {
    let Some(p) = on.packet() else {
        return;
    };
    if players.contains(on.entity) {
        return;
    }
    if matches!(
        p.action,
        PlayerAction::StartDestroyBlock
            | PlayerAction::ChangeDestroyDirection
            | PlayerAction::AbortDestroyBlock
            | PlayerAction::StopDestroyBlock
    ) {
        let request = BlockActionRequest {
            action: p.action,
            block_pos: p.pos,
            face: p.direction,
            sequence: p.sequence,
            entity: on.entity,
        };
        writer.write(request);
        commands.trigger(request);
    }
}

#[cfg(test)]
mod tests {

    use super::*;

    const CREATIVE_LIMIT: f64 = 6.0;

    struct ReachCase {
        name: &'static str,
        block: BlockPos,
        eye: DVec3,
        in_reach: bool,
    }

    #[test]
    fn brk_rch_001_the_reach_is_measured_to_the_nearest_point_of_the_cube() {
        let origin = BlockPos::new(0, 0, 0);
        let east = BlockPos::new(10, 0, 0);
        let cases = [
            ReachCase {
                name: "a gap of 5.99 to the side",
                block: east,
                eye: DVec3::new(10.0 - 5.99, 0.5, 0.5),
                in_reach: true,
            },
            ReachCase {
                name: "a gap of 6 to the side",
                block: east,
                eye: DVec3::new(10.0 - 6.0, 0.5, 0.5),
                in_reach: false,
            },
            ReachCase {
                name: "a gap of 5.95 above the top",
                block: origin,
                eye: DVec3::new(0.5, 1.0 + 5.95, 0.5),
                in_reach: true,
            },
            ReachCase {
                name: "a gap of 6.05 above the top",
                block: origin,
                eye: DVec3::new(0.5, 1.0 + 6.05, 0.5),
                in_reach: false,
            },
            ReachCase {
                name: "a diagonal of 4 to the corner",
                block: origin,
                eye: DVec3::new(-4.0, 0.5, -4.0),
                in_reach: true,
            },
            ReachCase {
                name: "a diagonal of 4.3 to the corner",
                block: origin,
                eye: DVec3::new(-4.3, 0.5, -4.3),
                in_reach: false,
            },
        ];

        for case in cases {
            assert_eq!(
                in_reach(case.eye, case.block, CREATIVE_LIMIT),
                case.in_reach,
                "{}",
                case.name
            );
        }
    }
}
