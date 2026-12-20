use alloc::vec::Vec;
use mcrs_minecraft_item_shape::SHAPES_776;
use mcrs_minecraft_item_shape::SHAPES_777;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::RawBytes;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_serverbound::action_id::{
    DROP_ITEM_776, DROP_STACK_776, LAST_ACTION_776, SIGN_BACK_776, SIGN_FRONT_776,
};
use mcrs_minecraft_protocol_serverbound::packet_ids::v776 as serverbound_v776;
use mcrs_minecraft_protocol_serverbound::packet_ids::v777 as serverbound_v777;
use mcrs_minecraft_protocol_translation_core::{
    Editor, Edits, Frame, HopContext, MALFORMED, Records, Remaps, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::Ctx;
use mcrs_minecraft_protocol_translation_rules::Handled;
use mcrs_minecraft_protocol_translation_rules::{entry_count, hashed_extent, map_claim_with};

use crate::stack;
use crate::state::State;
use mcrs_minecraft_item_component_key::data_component_type_keys::{
    DATA_COMPONENT_TYPE_776, DATA_COMPONENT_TYPE_777, DataComponentType, MAP_COLOR_776,
    SWING_ANIMATION_776,
};
use mcrs_minecraft_protocol_translation_rules::{CreativeTarget, Stacks, creative_slot};

const ABSENT: u8 = 0;
const PRESENT: u8 = 1;
const SWING_WINDOW_TICKS: u8 = 3;
const SIGN_LINES: usize = 4;
const MOVE_BODY_LEN: usize = 33;
const POSITION_LEN: usize = 8;
const SLOT_LEN: usize = 2;
const CLICK_SLOT_LEN: usize = 3;

pub(crate) fn pending_teleport(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let Some(teleport) = c.state.inbound.pending_teleport.take() else {
        return Ok(Handled::Pass);
    };
    if frame.id != serverbound_v776::play_serverbound::MOVE_PLAYER_POS_ROT {
        return Err(TranslateError::Internal);
    }
    accept_teleportation(&mut c.session.edits, teleport, frame.body, &mut c.out)?;
    Ok(Handled::Done)
}

pub(crate) fn accept_teleportation_packet(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let mut input = frame.body;
    let teleport = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    c.state.inbound.pending_teleport = Some(teleport);
    Ok(Handled::Done)
}

pub(crate) fn client_tick_end(
    c: &mut Ctx<'_, State>,
    _: Frame<'_>,
) -> Result<Handled, TranslateError> {
    c.state.inbound.ticks_since_use = c.state.inbound.ticks_since_use.saturating_add(1);
    Ok(Handled::Pass)
}

pub(crate) fn used(c: &mut Ctx<'_, State>, _: Frame<'_>) -> Result<Handled, TranslateError> {
    c.state.inbound.ticks_since_use = 0;
    Ok(Handled::Pass)
}

pub(crate) fn sign_update_packet(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    sign_update(&mut c.session.edits, frame.body, &mut c.out).map(|()| Handled::Done)
}

pub(crate) fn container_click_packet(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    container_click(c.hop, c.session, frame.body, &mut c.out).map(|()| Handled::Done)
}

pub(crate) fn creative_slot_packet(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let session = &mut *c.session;
    let mut stacks = Stacks::new(&c.hop.up, &[], &mut session.counters.pruned);
    let scratch = &mut session.scratch;
    set_creative_mode_slot(
        &mut stacks,
        &mut session.edits,
        scratch,
        frame.body,
        &mut c.out,
    )
}

fn accept_teleportation(
    edits: &mut Edits,
    teleport: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    if body.len() != MOVE_BODY_LEN {
        return Err(MALFORMED);
    }
    let placement = body.get(..MOVE_BODY_LEN - 1).ok_or(MALFORMED)?;
    out.edit(
        edits,
        serverbound_v777::play_serverbound::ACCEPT_TELEPORTATION,
        &[],
        |e| {
            let here = e.here();
            e.insert(&here, &(VarInt(teleport), RawBytes(placement)))
        },
    )
}

pub(crate) fn swing(c: &mut Ctx<'_, State>, frame: Frame<'_>) -> Result<Handled, TranslateError> {
    let (session, out) = (&mut *c.session, &mut c.out);
    let mut input = frame.body;
    let hand = Hand::decode(&mut input).map_err(|_| MALFORMED)?;
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    if hand == Hand::Main && c.state.inbound.ticks_since_use >= SWING_WINDOW_TICKS {
        out.edit(
            &mut session.edits,
            serverbound_v777::play_serverbound::PUNCH,
            &[],
            |_| Ok(()),
        )?;
    }
    Ok(Handled::Done)
}

pub(crate) fn player_action(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let (session, out, body) = (&mut *c.session, &mut c.out, frame.body);
    let mut input = body;
    let action = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    if !(0..=LAST_ACTION_776).contains(&action) {
        return Err(MALFORMED);
    }
    if action == DROP_STACK_776 || action == DROP_ITEM_776 {
        c.state.inbound.ticks_since_use = 0;
    }
    if action == 0 {
        return Ok(Handled::Pass);
    }
    out.edit(
        &mut session.edits,
        serverbound_v777::play_serverbound::PLAYER_ACTION,
        body,
        |e| {
            let field = e.read::<VarInt>()?;
            e.replace(&field, &VarInt(action.saturating_add(1)))
        },
    )?;
    Ok(Handled::Done)
}

fn sign_update(
    edits: &mut Edits,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    out.edit(
        edits,
        serverbound_v777::play_serverbound::SIGN_UPDATE,
        body,
        |e| {
            e.bytes(POSITION_LEN)?;
            let side = e.read::<u8>()?;
            let front = match *side.value() {
                0 => SIGN_BACK_776,
                1 => SIGN_FRONT_776,
                _ => return Err(MALFORMED),
            };
            e.remove(&side)?;
            for _ in 0..SIGN_LINES {
                e.read::<&[u8]>()?;
            }
            if !e.rest().is_empty() {
                return Err(MALFORMED);
            }
            let end = e.here();
            e.insert(&end, &VarInt(front))
        },
    )
}

fn set_creative_mode_slot(
    stacks: &mut Stacks<'_>,
    edits: &mut Edits,
    scratch: &mut Vec<u8>,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<Handled, TranslateError> {
    let mut peek = body;
    peek = peek.get(SLOT_LEN..).ok_or(MALFORMED)?;
    let count = VarInt::decode(&mut peek).map_err(|_| MALFORMED)?.0;
    if count < 0 {
        return Err(MALFORMED);
    }
    if count == 0 {
        return if peek.is_empty() {
            Ok(Handled::Pass)
        } else {
            Err(MALFORMED)
        };
    }
    let target = serverbound_v777::play_serverbound::SET_CREATIVE_MODE_SLOT;
    creative_slot(
        stacks,
        edits,
        scratch,
        CreativeTarget {
            packet: target,
            source: &SHAPES_776,
            shapes: &SHAPES_777,
        },
        body,
        out,
        stack::up,
    )?;
    Ok(Handled::Done)
}

fn native_item(remaps: &Remaps, item: u32) -> Result<i32, TranslateError> {
    i32::try_from(remaps.item.map(item)?).map_err(|_| TranslateError::Internal)
}

fn container_click(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let remaps = &hop.up;
    let resynced = &mut session.counters.resynced;
    out.edit(
        &mut session.edits,
        serverbound_v777::play_serverbound::CONTAINER_CLICK,
        body,
        |e| {
            e.read::<VarInt>()?;
            e.read::<VarInt>()?;
            e.bytes(CLICK_SLOT_LEN)?;
            e.read::<VarInt>()?;
            let changed = e.read::<VarInt>()?.value().0;
            if changed < 0 {
                return Err(MALFORMED);
            }
            for _ in 0..changed {
                e.bytes(SLOT_LEN)?;
                claim(resynced, remaps, e)?;
            }
            claim(resynced, remaps, e)?;
            if e.rest().is_empty() {
                Ok(())
            } else {
                Err(MALFORMED)
            }
        },
    )
}

fn claim(
    resynced: &mut u64,
    remaps: &Remaps,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let mut rest = e.rest();
    let (present, after) = rest.split_first().ok_or(MALFORMED)?;
    rest = after;
    match *present {
        ABSENT => return e.read::<u8>().map(drop),
        PRESENT => {}
        _ => return Err(MALFORMED),
    }
    let extent = hashed_extent(&mut rest)?;
    if !never_matches(extent)? {
        return map_claim_with(e, remaps, |id| component(remaps, id));
    }
    let field = e.read_to(rest)?;
    let mut extent = extent;
    let item = u32::try_from(VarInt::decode(&mut extent).map_err(|_| MALFORMED)?.0)
        .map_err(|_| MALFORMED)?;
    let present = VarInt(PRESENT.into());
    let item = VarInt(native_item(remaps, item)?);
    let empty = (VarInt(0), VarInt(0), VarInt(0));
    e.replace(&field, &(present, item, empty))?;
    *resynced = resynced.saturating_add(1);
    Ok(())
}

fn never_matches(mut claim: &[u8]) -> Result<bool, TranslateError> {
    VarInt::decode(&mut claim).map_err(|_| MALFORMED)?;
    VarInt::decode(&mut claim).map_err(|_| MALFORMED)?;
    let mut never = false;
    for _ in 0..entry_count(&mut claim)? {
        let component = VarInt::decode(&mut claim).map_err(|_| MALFORMED)?.0;
        claim = claim.get(4..).ok_or(MALFORMED)?;
        never |= never_component(component);
    }
    for _ in 0..entry_count(&mut claim)? {
        let component = VarInt::decode(&mut claim).map_err(|_| MALFORMED)?.0;
        never |= u32::try_from(component) == Ok(MAP_COLOR_776);
    }
    Ok(never)
}

fn never_component(id: i32) -> bool {
    let Ok(id) = u32::try_from(id) else {
        return false;
    };
    id == MAP_COLOR_776
        || matches!(
            DATA_COMPONENT_TYPE_776.key(id),
            Some(
                DataComponentType::Trim
                    | DataComponentType::ProvidesTrimMaterial
                    | DataComponentType::Instrument
                    | DataComponentType::BlockEntityData
                    | DataComponentType::EntityData
                    | DataComponentType::BucketEntityData
            )
        )
}

fn component(remaps: &Remaps, id: u32) -> Result<i32, TranslateError> {
    if id == SWING_ANIMATION_776 {
        return DATA_COMPONENT_TYPE_777
            .id(DataComponentType::AttackAnimation)
            .and_then(|id| i32::try_from(id).ok())
            .ok_or(TranslateError::Internal);
    }
    remaps.data_component_type.wire(id)
}
