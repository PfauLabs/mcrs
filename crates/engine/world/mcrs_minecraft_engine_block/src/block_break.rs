use crate::block_commands_ext::BlockCommandsExt;
use crate::block_turn::{BlockBreak, BlockTurn, CellWrite};
use crate::break_session::{ActiveDig, BreakSession, Crack, DelayedBreak};
use crate::dig_rate::{dig_rate, harvests};
use crate::diggers::Diggers;
use crate::use_item_on_request::UseItemOnRequest;
use bevy_ecs::entity::Entity;
use bevy_ecs::event::EntityEvent;
use bevy_ecs::message::{Message, MessageReader, MessageWriter};
use bevy_ecs::observer::On;
use bevy_ecs::query::With;
use bevy_ecs::system::{Commands, In, Local, Query, Res, ResMut};
use bevy_math::{DVec3, IVec3};
use mcrs_minecraft_attribute_key::attribute_keys::Attribute;
use mcrs_minecraft_block::block_schema::PropertyValue;
use mcrs_minecraft_block::definition::{BlockDefinitions, BlockStateFlags, Blocks, FluidState};
use mcrs_minecraft_block_behaviour::WriteKind;
use mcrs_minecraft_block_break::{Dig, Finish};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_engine_block_update::BlockBroken;
use mcrs_minecraft_engine_bus::{
    BlockActionAck, ColumnAudience, ColumnChange, DisconnectCause, OutboundPlayerPacket,
    PacketPayload, disconnect, to,
};
use mcrs_minecraft_engine_dimension::{Dimension, InDimension};
use mcrs_minecraft_engine_entity::Transform;
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_engine_packet_events::Received;
use mcrs_minecraft_engine_player_state::ClientOnGround;
use mcrs_minecraft_engine_player_state::PlayerBody;
use mcrs_minecraft_engine_player_state::UnloadedClient;
use mcrs_minecraft_engine_player_state::player_network_id;
use mcrs_minecraft_engine_section::WorldView;
use mcrs_minecraft_engine_session::{Owner, PlayerSession};
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_game_mode::{GameMode, PlayerGameMode};
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::{
    ClientboundBlockDestruction, ClientboundBlockUpdate, ClientboundLevelEvent,
};
use mcrs_minecraft_protocol_field::player::PlayerAction;
use mcrs_minecraft_protocol_serverbound::serverbound::ServerboundPlayerAction;
use mcrs_minecraft_random_tick::BlockUpdateFlags;
use mcrs_minecraft_text::Text;
use mcrs_minecraft_volume::{BlockVolume, Unavailable, Volume};
use mcrs_minecraft_wire::BlockStateNumber;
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

#[derive(Clone, Copy)]
struct Replaced {
    pos: BlockPos,
    old: BlockStateId,
    new: BlockStateId,
}

pub(crate) fn break_block(
    In(hit): In<BlockBreak>,
    definitions: Res<Blocks>,
    world: WorldView,
    dimensions: Query<Entity, With<Dimension>>,
    players: Query<&Owner>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut changes: MessageWriter<ColumnChange>,
    mut commands: Commands,
) -> Vec<CellWrite> {
    let Some(view) = (dimensions.single().ok()).and_then(|dimension| world.get(dimension)) else {
        return Vec::new();
    };
    let Ok(&Owner(breaker)) = players.get(hit.player) else {
        return Vec::new();
    };
    let (state, inside) = match view.block(hit.pos) {
        Ok(state) => (state, true),
        Err(Unavailable::Outside) => (definitions.default_state_of(Block::VoidAir.id()), false),
        Err(Unavailable::Unloaded | Unavailable::Foreign) => return Vec::new(),
    };
    let hit_part = (hit.pos, state);
    let mut events: SmallVec<[(BlockPos, BlockStateId); 3]> = SmallVec::new();
    events.push(hit_part);
    let mut changed: SmallVec<[(BlockPos, BlockStateId); 2]> = SmallVec::new();
    if inside {
        changed.push(hit_part);
    }

    if let Some((other, other_state)) =
        paired_part(|pos| view.block(pos).ok(), &definitions, state, hit.pos)
    {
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
        packets.write(to(breaker, break_event(main.0, main.1)));
    }

    for (pos, state) in events {
        changes.write(observed(pos, break_event(pos, state), Some(breaker)));
    }
    let replaced: SmallVec<[Replaced; 2]> = changed
        .into_iter()
        .filter_map(|(pos, old)| {
            let new = state_after_break(&definitions, old)?;
            Some(Replaced { pos, old, new })
        })
        .collect();
    if let Some(broken) = broken(&definitions, &hit, state, &replaced) {
        commands.trigger(broken);
    }
    replaced
        .into_iter()
        .map(|part| CellWrite {
            pos: part.pos,
            state: part.new,
            kind: WriteKind::Set,
            flags: BlockUpdateFlags::ALL,
        })
        .collect()
}

fn broken(
    definitions: &BlockDefinitions,
    hit: &BlockBreak,
    state: BlockStateId,
    replaced: &[Replaced],
) -> Option<BlockBroken> {
    let left = replaced.iter().find(|part| part.pos == hit.pos)?.new;
    let other = replaced
        .iter()
        .find(|part| part.pos != hit.pos)
        .map(|part| (part.pos, part.old));
    Some(BlockBroken {
        at: hit.pos,
        state,
        left,
        other,
        drops: hit.drops,
        harvests: harvests(definitions, state),
        breaker: hit.player,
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
    )>,
    mut packets: MessageWriter<OutboundPlayerPacket>,
    mut changes: MessageWriter<ColumnChange>,
    world: WorldView,
    definitions: Option<Res<Blocks>>,
    mut diggers: ResMut<Diggers>,
    mut commands: Commands,
) {
    let Some(definitions) = definitions else {
        return;
    };
    let request = requested.event();
    let Ok((&Owner(session), mode, body, dimension, transform, &on_ground, mut digging)) =
        players.get_mut(request.entity)
    else {
        return;
    };
    let pos = request.block_pos;
    let dimensions = body.dimensions();
    let eye = dimensions.eye(transform.translation);
    let limit = reach(body.attributes.map(Attributes::instances));
    if !limit.is_some_and(|limit| in_reach(eye, pos, limit)) {
        let aborts = request.action == PlayerAction::AbortDestroyBlock;
        if mode.0 == GameMode::Survival && aborts && digging.dig.is_some() {
            remove_cracks(&mut changes, session, digging.dig.take(), pos);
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
            remove_cracks(&mut changes, session, digging.dig.take(), pos);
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

    let old_state = match view.block(pos) {
        Ok(state) => state,
        Err(Unavailable::Outside) => void_air,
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
            let rate = dig_rate(
                &definitions,
                &view,
                old_state,
                eye,
                dimensions.width,
                on_ground,
            );
            if request.action == PlayerAction::StartDestroyBlock {
                if air || rate < 1.0 {
                    if let Some(replaced) = digging.dig
                        && let Ok(state) = view.block(replaced.crack.pos)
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
                    if !diggers.0.contains(&request.entity) {
                        diggers.0.push(request.entity);
                    }
                    return;
                }
            } else {
                let Some(dig) = digging.dig.filter(|dig| dig.crack.pos == pos && !air) else {
                    return;
                };
                match dig.crack.dig.finish(rate) {
                    Finish::Break => {
                        digging.dig = None;
                        changes.write(destruction(session, pos, DESTRUCTION_NONE));
                    }
                    Finish::DelayedBreak if digging.delayed.is_none() => {
                        digging.dig = None;
                        digging.delayed = Some(DelayedBreak {
                            crack: dig.crack,
                            state: old_state,
                        });
                        return;
                    }
                    Finish::DelayedBreak | Finish::Stay => return,
                }
            }
        }
    }
    commands.apply_blocks(BlockTurn::Break(BlockBreak {
        pos,
        player: request.entity,
        drops: mode.0 == GameMode::Survival,
    }));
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
