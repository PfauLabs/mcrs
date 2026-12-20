use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::RawBytes;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_translation_core::ids::{v776, v777};
use mcrs_minecraft_protocol_translation_core::{
    Editor, Edits, Frame, HopContext, Malformed, Phase, Records, Remaps, SessionState,
    TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::{entry_count, hashed_extent, map_claim_with};

use crate::data::registry_ids::{v776 as older, v777 as newer};
use crate::stack;
use mcrs_minecraft_protocol_translation_stack::Stacks;

const ABSENT: u8 = 0;
const PRESENT: u8 = 1;
const SWING_WINDOW_TICKS: u8 = 3;
const DROP_STACK: i32 = 3;
const DROP_ITEM: i32 = 4;
const LAST_ACTION: i32 = 6;
const FRONT_SIDE: i32 = 1;
const BACK_SIDE: i32 = 0;
const SIGN_LINES: usize = 4;
const MOVE_BODY_LEN: usize = 33;
const POSITION_LEN: usize = 8;
const SLOT_LEN: usize = 2;
const CLICK_SLOT_LEN: usize = 3;

fn malformed() -> TranslateError {
    TranslateError::Malformed(Malformed::Body)
}

pub(crate) fn up(
    hop: &HopContext,
    session: &mut SessionState,
    phase: Phase,
    frame: Frame<'_>,
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    if phase != Phase::Game {
        return Ok(false);
    }
    let body = frame.body;
    if let Some(teleport) = session.inbound.pending_teleport.take() {
        if frame.id != v776::play_serverbound::MOVE_PLAYER_POS_ROT {
            return Err(TranslateError::Internal);
        }
        accept_teleportation(&mut session.edits, teleport, body, out)?;
        return Ok(true);
    }
    match frame.id {
        v776::play_serverbound::ACCEPT_TELEPORTATION => {
            let mut input = body;
            let teleport = VarInt::decode(&mut input).map_err(|_| malformed())?.0;
            if !input.is_empty() {
                return Err(malformed());
            }
            session.inbound.pending_teleport = Some(teleport);
            Ok(true)
        }
        v776::play_serverbound::SWING => swing(session, body, out),
        v776::play_serverbound::CLIENT_TICK_END => {
            session.inbound.ticks_since_use = session.inbound.ticks_since_use.saturating_add(1);
            Ok(false)
        }
        v776::play_serverbound::USE_ITEM_ON
        | v776::play_serverbound::USE_ITEM
        | v776::play_serverbound::INTERACT => {
            session.inbound.ticks_since_use = 0;
            Ok(false)
        }
        v776::play_serverbound::PLAYER_ACTION => player_action(session, body, out),
        v776::play_serverbound::SIGN_UPDATE => {
            sign_update(&mut session.edits, body, out).map(|()| true)
        }
        v776::play_serverbound::CONTAINER_CLICK => {
            container_click(hop, session, body, out).map(|()| true)
        }
        v776::play_serverbound::SET_CREATIVE_MODE_SLOT => {
            let mut stacks = Stacks::new(&hop.up, &[], &mut session.counters.pruned);
            creative_slot(&mut stacks, &mut session.edits, body, out)
        }
        _ => Ok(false),
    }
}

fn accept_teleportation(
    edits: &mut Edits,
    teleport: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    if body.len() != MOVE_BODY_LEN {
        return Err(malformed());
    }
    let placement = body.get(..MOVE_BODY_LEN - 1).ok_or_else(malformed)?;
    out.edit(
        edits,
        v777::play_serverbound::ACCEPT_TELEPORTATION,
        &[],
        |e| {
            let here = e.here();
            e.insert(&here, &(VarInt(teleport), RawBytes(placement)))
        },
    )
}

fn swing(
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut input = body;
    let hand = Hand::decode(&mut input).map_err(|_| malformed())?;
    if !input.is_empty() {
        return Err(malformed());
    }
    if hand == Hand::Main && session.inbound.ticks_since_use >= SWING_WINDOW_TICKS {
        out.edit(
            &mut session.edits,
            v777::play_serverbound::PUNCH,
            &[],
            |_| Ok(()),
        )?;
    }
    Ok(true)
}

fn player_action(
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut input = body;
    let action = VarInt::decode(&mut input).map_err(|_| malformed())?.0;
    if !(0..=LAST_ACTION).contains(&action) {
        return Err(malformed());
    }
    if action == DROP_STACK || action == DROP_ITEM {
        session.inbound.ticks_since_use = 0;
    }
    if action == 0 {
        return Ok(false);
    }
    out.edit(
        &mut session.edits,
        v777::play_serverbound::PLAYER_ACTION,
        body,
        |e| {
            let field = e.read::<VarInt>()?;
            e.replace(&field, &VarInt(action.saturating_add(1)))
        },
    )?;
    Ok(true)
}

fn sign_update(
    edits: &mut Edits,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    out.edit(edits, v777::play_serverbound::SIGN_UPDATE, body, |e| {
        e.bytes(POSITION_LEN)?;
        let side = e.read::<u8>()?;
        let front = match *side.value() {
            0 => BACK_SIDE,
            1 => FRONT_SIDE,
            _ => return Err(malformed()),
        };
        e.remove(&side)?;
        for _ in 0..SIGN_LINES {
            e.read::<&[u8]>()?;
        }
        if !e.rest().is_empty() {
            return Err(malformed());
        }
        let end = e.here();
        e.insert(&end, &VarInt(front))
    })
}

fn creative_slot(
    stacks: &mut Stacks<'_>,
    edits: &mut Edits,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut peek = body;
    peek = peek.get(SLOT_LEN..).ok_or_else(malformed)?;
    let count = VarInt::decode(&mut peek).map_err(|_| malformed())?.0;
    if count < 0 {
        return Err(malformed());
    }
    if count == 0 {
        return if peek.is_empty() {
            Ok(false)
        } else {
            Err(malformed())
        };
    }
    out.edit(
        edits,
        v777::play_serverbound::SET_CREATIVE_MODE_SLOT,
        body,
        |e| {
            e.bytes(SLOT_LEN)?;
            stack::up(stacks, e)?;
            if e.rest().is_empty() {
                Ok(())
            } else {
                Err(malformed())
            }
        },
    )?;
    Ok(true)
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
        v777::play_serverbound::CONTAINER_CLICK,
        body,
        |e| {
            e.read::<VarInt>()?;
            e.read::<VarInt>()?;
            e.bytes(CLICK_SLOT_LEN)?;
            e.read::<VarInt>()?;
            let changed = e.read::<VarInt>()?.value().0;
            if changed < 0 {
                return Err(malformed());
            }
            for _ in 0..changed {
                e.bytes(SLOT_LEN)?;
                claim(resynced, remaps, e)?;
            }
            claim(resynced, remaps, e)?;
            if e.rest().is_empty() {
                Ok(())
            } else {
                Err(malformed())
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
    let (present, after) = rest.split_first().ok_or_else(malformed)?;
    rest = after;
    match *present {
        ABSENT => return e.read::<u8>().map(drop),
        PRESENT => {}
        _ => return Err(malformed()),
    }
    let extent = hashed_extent(&mut rest)?;
    if !never_matches(extent)? {
        return map_claim_with(e, remaps, |id| component(remaps, id));
    }
    let field = e.read_to(rest)?;
    let mut extent = extent;
    let item = u32::try_from(VarInt::decode(&mut extent).map_err(|_| malformed())?.0)
        .map_err(|_| malformed())?;
    let present = VarInt(PRESENT.into());
    let item = VarInt(native_item(remaps, item)?);
    let empty = (VarInt(0), VarInt(0), VarInt(0));
    e.replace(&field, &(present, item, empty))?;
    *resynced = resynced.saturating_add(1);
    Ok(())
}

fn never_matches(mut claim: &[u8]) -> Result<bool, TranslateError> {
    VarInt::decode(&mut claim).map_err(|_| malformed())?;
    VarInt::decode(&mut claim).map_err(|_| malformed())?;
    let mut never = false;
    for _ in 0..entry_count(&mut claim)? {
        let component = VarInt::decode(&mut claim).map_err(|_| malformed())?.0;
        claim = claim.get(4..).ok_or_else(malformed)?;
        never |= is_component(component, older::data_component_type::MAP_COLOR)
            || is_component(component, older::data_component_type::TRIM)
            || is_component(
                component,
                older::data_component_type::PROVIDES_TRIM_MATERIAL,
            )
            || is_component(component, older::data_component_type::INSTRUMENT)
            || is_component(component, older::data_component_type::BLOCK_ENTITY_DATA)
            || is_component(component, older::data_component_type::ENTITY_DATA)
            || is_component(component, older::data_component_type::BUCKET_ENTITY_DATA);
    }
    for _ in 0..entry_count(&mut claim)? {
        let component = VarInt::decode(&mut claim).map_err(|_| malformed())?.0;
        never |= is_component(component, older::data_component_type::MAP_COLOR);
    }
    Ok(never)
}

fn is_component(id: i32, component: u16) -> bool {
    id == i32::from(component)
}

fn component(remaps: &Remaps, id: u32) -> Result<i32, TranslateError> {
    if id == u32::from(older::data_component_type::SWING_ANIMATION) {
        return Ok(i32::from(newer::data_component_type::ATTACK_ANIMATION));
    }
    remaps.data_component_type.wire(id)
}
