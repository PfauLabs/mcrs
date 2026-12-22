use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use mcrs_minecraft_protocol_field::entity::METADATA_END;

use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_item_stack_wire::scan_wire;
use mcrs_minecraft_protocol::frame::Translated;
use mcrs_minecraft_protocol::nbt::nbt_tag::NbtTag;
use mcrs_minecraft_protocol::{Decode, Encode, RawBytes, VarInt};
use mcrs_minecraft_protocol_clientbound::packet_ids::v772::play_clientbound as target;
use mcrs_minecraft_protocol_clientbound::packet_ids::v773::play_clientbound as source;
use mcrs_minecraft_protocol_clientbound::player_list::PlayerListActions;
use mcrs_minecraft_protocol_clientbound::{PositionFlag, PositionFlags};
use mcrs_minecraft_protocol_field::ByteAngle;
use mcrs_minecraft_protocol_field::position_delta::STEPS_PER_BLOCK;
use mcrs_minecraft_protocol_translation_core::{
    Frame, HopContext, MALFORMED, Phase, Records, SessionState, TranslateError, drop_unmapped,
};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled};

use crate::entity::Subject;
use crate::entity::{self, Spawn};
use crate::stack;
use crate::state::{Npc, NpcHold, NpcPose, NpcSlot, Npcs, State};

pub(crate) const TEAM: &str = "mcrs.npc";

const ONE: VarInt = VarInt(1);
const NO_PROPERTIES: [u8; 1] = [0];
const TEAM_CREATE: u8 = 0;
const TEAM_JOIN: u8 = 3;
const TEAM_LEAVE: u8 = 4;
const TEAM_FLAGS: u8 = 3;
const NEVER: VarInt = VarInt(1);
const RESET: VarInt = VarInt(21);
const MORE_SLOTS: u8 = 0x80;
const SLOT: u8 = 0x7F;
const NO_VELOCITY: [i16; 3] = [0; 3];

pub(crate) fn session_packet(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    session_down(c.hop, c.session, &mut c.state.npcs, frame, &mut c.out)?;
    Ok(Handled::Done)
}

fn session_down(
    hop: &HopContext,
    state: &mut SessionState,
    npcs: &mut Npcs,
    frame: Frame<'_>,
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    if releases_before(hop, npcs, frame)? {
        release(hop, state, npcs, out)?;
    }
    if npcs.hold.is_none() {
        return handle(hop, state, npcs, frame, out);
    }
    let start = out.buf.len();
    let ends = ends_hold(npcs, frame)?;
    handle(hop, state, npcs, frame, out)?;
    let hold = npcs.hold.as_mut().ok_or(TranslateError::Internal)?;
    let written = out.buf.get(start..).ok_or(TranslateError::Internal)?;
    hold.records.extend_from_slice(written);
    out.buf.truncate(start);
    if ends {
        release(hop, state, npcs, out)?;
    }
    Ok(())
}

pub fn level_end(c: &mut Ctx<'_, State>) -> Result<(), TranslateError> {
    let uuids = c.state.npcs.end_level();
    if uuids.is_empty() {
        return Ok(());
    }
    info_remove(c.session, &uuids, &mut c.out)
}

fn first_entity(body: &[u8]) -> Result<i32, TranslateError> {
    let mut input = body;
    VarInt::decode(&mut input)
        .map(|entity| entity.0)
        .map_err(|_| MALFORMED)
}

fn removed_entities(body: &[u8]) -> Result<impl Iterator<Item = i32> + '_, TranslateError> {
    let mut input = body;
    let count = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let count = usize::try_from(count).map_err(|_| MALFORMED)?;
    let mut entities = input;
    for _ in 0..count {
        VarInt::decode(&mut input).map_err(|_| MALFORMED)?;
    }
    Ok((0..count).filter_map(move |_| VarInt::decode(&mut entities).ok().map(|entity| entity.0)))
}

fn is_mannequin(hop: &HopContext, kind: u32) -> Result<bool, TranslateError> {
    let types = hop.down.from.entity_types.ok_or(TranslateError::Internal)?;
    Ok(types.key(kind) == Some(EntityType::Mannequin))
}

fn releases_before(
    hop: &HopContext,
    npcs: &Npcs,
    frame: Frame<'_>,
) -> Result<bool, TranslateError> {
    let Some(hold) = npcs.hold.as_ref() else {
        return Ok(false);
    };
    match frame.id {
        source::ADD_ENTITY => {
            let spawn = entity::spawn(frame.body)?;
            Ok(is_mannequin(hop, spawn.kind)? || spawn.entity == hold.entity)
        }
        source::REMOVE_ENTITIES => {
            Ok(removed_entities(frame.body)?.any(|entity| entity == hold.entity))
        }
        _ => Ok(false),
    }
}

fn ends_hold(npcs: &Npcs, frame: Frame<'_>) -> Result<bool, TranslateError> {
    let Some(hold) = npcs.hold.as_ref() else {
        return Ok(false);
    };
    match frame.id {
        source::SET_ENTITY_DATA => Ok(first_entity(frame.body)? == hold.entity),
        source::BUNDLE_DELIMITER => Ok(npcs.bundle_open),
        _ => Ok(false),
    }
}

fn handle(
    hop: &HopContext,
    state: &mut SessionState,
    npcs: &mut Npcs,
    frame: Frame<'_>,
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    match frame.id {
        source::ADD_ENTITY => add_entity(hop, state, npcs, frame.body, out),
        source::REMOVE_ENTITIES => remove_entities(hop, state, npcs, frame, out),
        source::SET_ENTITY_DATA => entity_data(hop, state, npcs, frame.body, out),
        source::SET_EQUIPMENT => {
            store_equipment(hop, npcs, frame.body)?;
            entity_down(hop, state, frame, out)
        }
        source::BUNDLE_DELIMITER => {
            npcs.bundle_open = !npcs.bundle_open;
            entity_down(hop, state, frame, out)
        }
        _ => {
            move_pose(npcs, frame)?;
            entity_down(hop, state, frame, out)
        }
    }
}

fn add_entity(
    hop: &HopContext,
    state: &mut SessionState,
    npcs: &mut Npcs,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let spawn = entity::spawn(body)?;
    if let Some(old) = npcs.forget(spawn.entity) {
        remove(state, &[old], out)?;
    }
    if !is_mannequin(hop, spawn.kind)? {
        return entity::add_entity(hop, state, body, out);
    }
    if !state.entities.contains_key(&spawn.entity) {
        state.count_drop();
        return Ok(());
    }
    let same_uuid = npcs
        .list
        .extract_if(.., |npc| npc.uuid == spawn.uuid)
        .next();
    if let Some(old) = same_uuid {
        remove(state, &[old], out)?;
    }
    npcs.list.push(npc(&spawn));
    if npcs.bundle_open {
        npcs.hold = Some(NpcHold {
            entity: spawn.entity,
            records: Vec::new(),
        });
        return Ok(());
    }
    spawn_npc(hop, state, npcs, spawn.entity, out)
}

fn npc(spawn: &Spawn) -> Npc {
    Npc {
        entity: spawn.entity,
        uuid: spawn.uuid,
        data: spawn.data,
        velocity: spawn.motion.legacy_velocity(),
        pose: NpcPose {
            position: spawn.position,
            pitch: spawn.pitch,
            yaw: spawn.yaw,
            head_yaw: spawn.head_yaw,
        },
        properties: Vec::new(),
        spawned: false,
        values: Vec::new(),
        equipment: Vec::new(),
    }
}

fn remove_entities(
    hop: &HopContext,
    state: &mut SessionState,
    npcs: &mut Npcs,
    frame: Frame<'_>,
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    entity_down(hop, state, frame, out)?;
    let mut removed = Vec::new();
    for entity in removed_entities(frame.body)? {
        if let Some(npc) = npcs.forget(entity) {
            removed.push(npc);
        }
    }
    remove(state, &removed, out)
}

fn entity_data(
    hop: &HopContext,
    state: &mut SessionState,
    npcs: &mut Npcs,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let entity = first_entity(body)?;
    let start = out.buf.len();
    let subject = if npcs.get(entity).is_some() {
        Subject::Npc
    } else {
        Subject::Entity
    };
    let data = entity::entity_data(hop, state, subject, body, out)?;
    let Some(npc) = npcs.get_mut(entity) else {
        return Ok(());
    };
    for value in data.values {
        match npc.values.iter_mut().find(|kept| kept.index == value.index) {
            Some(kept) => *kept = value,
            None => npc.values.push(value),
        }
    }
    let Some(properties) = data.properties else {
        return Ok(());
    };
    if properties == npc.properties {
        return Ok(());
    }
    npc.properties = properties;
    if !npc.spawned {
        return Ok(());
    }
    out.buf.truncate(start);
    respawn(hop, state, npcs, entity, out)
}

fn respawn(
    hop: &HopContext,
    state: &mut SessionState,
    npcs: &mut Npcs,
    entity: i32,
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let Some(npc) = npcs.get_mut(entity) else {
        return Err(TranslateError::Internal);
    };
    npc.velocity = NO_VELOCITY;
    npc.spawned = false;
    let uuid = npc.uuid;
    let mut data = Vec::new();
    VarInt(entity)
        .encode(&mut data)
        .map_err(|_| TranslateError::Internal)?;
    for value in &npc.values {
        data.extend_from_slice(&value.entry);
    }
    data.push(METADATA_END);
    let mut equipment = Vec::new();
    VarInt(entity)
        .encode(&mut equipment)
        .map_err(|_| TranslateError::Internal)?;
    let last = npc.equipment.len().saturating_sub(1);
    for (at, slot) in npc.equipment.iter().enumerate() {
        let more = if at < last { MORE_SLOTS } else { 0 };
        equipment.push(slot.slot | more);
        equipment.extend_from_slice(&slot.stack);
    }
    let has_values = !npc.values.is_empty();
    let has_equipment = !npc.equipment.is_empty();
    out.edit(&mut state.edits, target::REMOVE_ENTITIES, &[], |e| {
        let here = e.here();
        e.insert(&here, &(ONE, VarInt(entity)))
    })?;
    info_remove(state, &[uuid], out)?;
    spawn_npc(hop, state, npcs, entity, out)?;
    let counters = state.counters;
    if has_values {
        entity::entity_data(hop, state, Subject::Npc, &data, out)?;
    }
    if has_equipment {
        entity_down(
            hop,
            state,
            Frame {
                id: source::SET_EQUIPMENT,
                body: &equipment,
            },
            out,
        )?;
    }
    state.counters = counters;
    Ok(())
}

fn release(
    hop: &HopContext,
    state: &mut SessionState,
    npcs: &mut Npcs,
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let Some(hold) = npcs.hold.take() else {
        return Ok(());
    };
    if npcs.get(hold.entity).is_some_and(|npc| !npc.spawned) {
        spawn_npc(hop, state, npcs, hold.entity, out)?;
    }
    out.buf.extend_from_slice(&hold.records);
    Ok(())
}

fn name(entity: i32) -> String {
    format!("npc-{:08x}", entity.cast_unsigned())
}

fn spawn_npc(
    hop: &HopContext,
    state: &mut SessionState,
    npcs: &mut Npcs,
    entity: i32,
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let Some(npc) = npcs.get_mut(entity) else {
        return Err(TranslateError::Internal);
    };
    npc.spawned = true;
    let npc = npc.clone();
    let name = name(entity);
    let properties: &[u8] = if npc.properties.is_empty() {
        &NO_PROPERTIES
    } else {
        &npc.properties
    };
    out.edit(&mut state.edits, target::PLAYER_INFO_UPDATE, &[], |e| {
        let here = e.here();
        e.insert(
            &here,
            &(
                PlayerListActions::new().with_add_player(true).into_bits(),
                ONE,
                npc.uuid,
                (name.as_str(), RawBytes(properties)),
            ),
        )
    })?;
    if npcs.team_sent {
        team_names(state, TEAM_JOIN, &[name.as_str()], out)?;
    } else {
        npcs.team_sent = true;
        let display = NbtTag::String(String::from(TEAM));
        let empty = NbtTag::String(String::new());
        out.edit(&mut state.edits, target::SET_PLAYER_TEAM, &[], |e| {
            let here = e.here();
            e.insert(
                &here,
                &(
                    (TEAM, TEAM_CREATE, &display, TEAM_FLAGS),
                    (NEVER, NEVER, RESET),
                    (&empty, &empty),
                    (ONE, name.as_str()),
                ),
            )
        })?;
    }
    let pose = npc.pose;
    let player = hop
        .down
        .to
        .entity_types
        .and_then(|types| types.id(EntityType::Player))
        .ok_or(TranslateError::Internal)?;
    out.edit(&mut state.edits, target::ADD_ENTITY, &[], |e| {
        let here = e.here();
        e.insert(
            &here,
            &(
                (VarInt(entity), npc.uuid, VarInt(player.cast_signed())),
                pose.position,
                (pose.pitch, pose.yaw, pose.head_yaw),
                (VarInt(npc.data), npc.velocity),
            ),
        )
    })?;
    state.count_emulation();
    Ok(())
}

fn remove(
    state: &mut SessionState,
    gone: &[Npc],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let spawned: Vec<&Npc> = gone.iter().filter(|npc| npc.spawned).collect();
    if spawned.is_empty() {
        return Ok(());
    }
    let uuids: Vec<u128> = spawned.iter().map(|npc| npc.uuid).collect();
    info_remove(state, &uuids, out)?;
    let names: Vec<String> = spawned.iter().map(|npc| name(npc.entity)).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    team_names(state, TEAM_LEAVE, &names, out)
}

fn info_remove(
    state: &mut SessionState,
    uuids: &[u128],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    out.edit(&mut state.edits, target::PLAYER_INFO_REMOVE, &[], |e| {
        let here = e.here();
        e.insert(&here, &uuids)
    })
}

fn team_names(
    state: &mut SessionState,
    method: u8,
    names: &[&str],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    out.edit(&mut state.edits, target::SET_PLAYER_TEAM, &[], |e| {
        let here = e.here();
        e.insert(&here, &(TEAM, method, names))
    })
}

fn store_equipment(hop: &HopContext, npcs: &mut Npcs, body: &[u8]) -> Result<(), TranslateError> {
    let mut input = body;
    let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let Some(npc) = npcs.get_mut(entity) else {
        return Ok(());
    };
    loop {
        let slot = u8::decode(&mut input).map_err(|_| MALFORMED)?;
        let stack = input;
        scan_wire(
            &hop.down.from.stacks,
            &mut input,
            &mut |_, _| {},
            &mut |_| {},
        )
        .map_err(TranslateError::from)?;
        let len = stack
            .len()
            .checked_sub(input.len())
            .ok_or(TranslateError::Internal)?;
        let stack = stack.get(..len).ok_or(TranslateError::Internal)?;
        let index = slot & SLOT;
        match npc.equipment.iter_mut().find(|kept| kept.slot == index) {
            Some(kept) => {
                kept.stack.clear();
                kept.stack.extend_from_slice(stack);
            }
            None => npc.equipment.push(NpcSlot {
                slot: index,
                stack: stack.to_vec(),
            }),
        }
        if slot & MORE_SLOTS == 0 {
            return Ok(());
        }
    }
}

fn angle(degrees: f32) -> u8 {
    ByteAngle::from_degrees(degrees).0
}

fn degrees(angle: u8) -> f32 {
    ByteAngle(angle).to_degrees()
}

fn move_pose(npcs: &mut Npcs, frame: Frame<'_>) -> Result<(), TranslateError> {
    let mut input = frame.body;
    let entity = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let Some(npc) = npcs.get_mut(entity) else {
        return Ok(());
    };
    let pose = &mut npc.pose;
    match frame.id {
        source::MOVE_ENTITY_POS | source::MOVE_ENTITY_POS_ROT => {
            let delta = <[i16; 3]>::decode(&mut input).map_err(|_| MALFORMED)?;
            for (axis, delta) in pose.position.iter_mut().zip(delta) {
                *axis += f64::from(delta) / STEPS_PER_BLOCK;
            }
            if frame.id == source::MOVE_ENTITY_POS_ROT {
                pose.yaw = u8::decode(&mut input).map_err(|_| MALFORMED)?;
                pose.pitch = u8::decode(&mut input).map_err(|_| MALFORMED)?;
            }
        }
        source::MOVE_ENTITY_ROT => {
            pose.yaw = u8::decode(&mut input).map_err(|_| MALFORMED)?;
            pose.pitch = u8::decode(&mut input).map_err(|_| MALFORMED)?;
        }
        source::ROTATE_HEAD => {
            pose.head_yaw = u8::decode(&mut input).map_err(|_| MALFORMED)?;
        }
        source::ENTITY_POSITION_SYNC => {
            pose.position = <[f64; 3]>::decode(&mut input).map_err(|_| MALFORMED)?;
            <[f64; 3]>::decode(&mut input).map_err(|_| MALFORMED)?;
            pose.yaw = angle(f32::decode(&mut input).map_err(|_| MALFORMED)?);
            pose.pitch = angle(f32::decode(&mut input).map_err(|_| MALFORMED)?);
        }
        source::TELEPORT_ENTITY => {
            let position = <[f64; 3]>::decode(&mut input).map_err(|_| MALFORMED)?;
            <[f64; 3]>::decode(&mut input).map_err(|_| MALFORMED)?;
            let yaw = f32::decode(&mut input).map_err(|_| MALFORMED)?;
            let pitch = f32::decode(&mut input).map_err(|_| MALFORMED)?;
            let relatives = PositionFlags::decode(&mut input).map_err(|_| MALFORMED)?;
            let axes = [PositionFlag::X, PositionFlag::Y, PositionFlag::Z];
            for ((axis, value), flag) in pose.position.iter_mut().zip(position).zip(axes) {
                *axis = if relatives.contains(flag) {
                    *axis + value
                } else {
                    value
                };
            }
            pose.yaw = turned(pose.yaw, yaw, relatives, PositionFlag::YRot);
            pose.pitch = turned(pose.pitch, pitch, relatives, PositionFlag::XRot);
        }
        _ => {}
    }
    Ok(())
}

fn turned(kept: u8, value: f32, relatives: PositionFlags, flag: PositionFlag) -> u8 {
    if relatives.contains(flag) {
        angle(degrees(kept) + value)
    } else {
        angle(value)
    }
}

fn entity_down(
    hop: &HopContext,
    state: &mut SessionState,
    frame: Frame<'_>,
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let Frame { id, body } = frame;
    if stack::item_packets(hop, state, id, body, out)? {
        return Ok(());
    }
    if drop_unmapped(state, hop.plans.down(Phase::Game), id) == Translated::Unchanged {
        let target = hop
            .plans
            .down(Phase::Game)
            .map_or(Ok(id), |plan| plan.renumber(id))?;
        out.copy(target, body)?;
    }
    Ok(())
}
