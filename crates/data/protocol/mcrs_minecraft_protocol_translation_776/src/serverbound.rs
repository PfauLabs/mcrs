use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_translation_core::ids::{v776, v777};
use mcrs_minecraft_protocol_translation_core::{
    Cursor, Frame, HopContext, Malformed, Phase, Records, Remaps, SessionState, TranslateError,
    entry_count, hashed_extent, map_claim_with, read_var_int, take,
};

use crate::data::registry_ids::{v776 as older, v777 as newer};
use crate::stack;
use crate::stack::Stacks;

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
        accept_teleportation(teleport, body, out)?;
        return Ok(true);
    }
    match frame.id {
        v776::play_serverbound::ACCEPT_TELEPORTATION => {
            let mut input = body;
            let teleport = read_var_int(&mut input)?;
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
        v776::play_serverbound::SIGN_UPDATE => sign_update(body, out).map(|()| true),
        v776::play_serverbound::CONTAINER_CLICK => {
            container_click(hop, session, body, out).map(|()| true)
        }
        v776::play_serverbound::SET_CREATIVE_MODE_SLOT => {
            let mut stacks = Stacks::new(&hop.up, &[], &mut session.counters.pruned);
            creative_slot(&mut stacks, body, out)
        }
        _ => Ok(false),
    }
}

fn accept_teleportation(
    teleport: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    if body.len() != MOVE_BODY_LEN {
        return Err(malformed());
    }
    let placement = body.get(..MOVE_BODY_LEN - 1).ok_or_else(malformed)?;
    out.packet(v777::play_serverbound::ACCEPT_TELEPORTATION, |bytes| {
        bytes.put_encoded(&VarInt(teleport))?;
        bytes.put(placement)?;
        Ok(())
    })
}

fn swing(
    session: &SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut input = body;
    let hand = Hand::decode(&mut input).map_err(|_| malformed())?;
    if !input.is_empty() {
        return Err(malformed());
    }
    if hand == Hand::Main && session.inbound.ticks_since_use >= SWING_WINDOW_TICKS {
        out.packet(v777::play_serverbound::PUNCH, |_| Ok(()))?;
    }
    Ok(true)
}

fn player_action(
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut input = body;
    let action = read_var_int(&mut input)?;
    if !(0..=LAST_ACTION).contains(&action) {
        return Err(malformed());
    }
    if action == DROP_STACK || action == DROP_ITEM {
        session.inbound.ticks_since_use = 0;
    }
    if action == 0 {
        return Ok(false);
    }
    out.packet(v777::play_serverbound::PLAYER_ACTION, |bytes| {
        bytes.put_encoded(&VarInt(action.saturating_add(1)))?;
        bytes.put(input)?;
        Ok(())
    })?;
    Ok(true)
}

fn sign_update(body: &[u8], out: &mut Records<'_>) -> Result<(), TranslateError> {
    out.rewrite(v777::play_serverbound::SIGN_UPDATE, body, |c| {
        c.array::<POSITION_LEN>()?;
        let at = c.at();
        let front = match c.array()? {
            [0] => BACK_SIDE,
            [1] => FRONT_SIDE,
            _ => return Err(malformed()),
        };
        c.cut(at)?;
        for _ in 0..SIGN_LINES {
            c.string()?;
        }
        if !c.rest().is_empty() {
            return Err(malformed());
        }
        c.put_encoded(&VarInt(front))
    })
}

fn creative_slot(
    stacks: &mut Stacks<'_>,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut peek = body;
    take(&mut peek, SLOT_LEN)?;
    let count = read_var_int(&mut peek)?;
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
    out.rewrite(v777::play_serverbound::SET_CREATIVE_MODE_SLOT, body, |c| {
        c.bytes(SLOT_LEN)?;
        stack::up(stacks, c)?;
        if c.rest().is_empty() {
            Ok(())
        } else {
            Err(malformed())
        }
    })?;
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
    out.rewrite(v777::play_serverbound::CONTAINER_CLICK, body, |c| {
        c.var_int()?;
        c.var_int()?;
        c.array::<CLICK_SLOT_LEN>()?;
        c.var_int()?;
        let changed = c.var_int()?;
        if changed < 0 {
            return Err(malformed());
        }
        for _ in 0..changed {
            c.array::<SLOT_LEN>()?;
            claim(session, remaps, c)?;
        }
        claim(session, remaps, c)?;
        if c.rest().is_empty() {
            Ok(())
        } else {
            Err(malformed())
        }
    })
}

fn claim(
    session: &mut SessionState,
    remaps: &Remaps,
    c: &mut Cursor<'_, '_>,
) -> Result<(), TranslateError> {
    let mut rest = c.rest();
    match take(&mut rest, 1)? {
        [ABSENT] => return c.array::<1>().map(drop),
        [PRESENT] => {}
        _ => return Err(malformed()),
    }
    let extent = hashed_extent(&mut rest)?;
    if !never_matches(extent)? {
        return map_claim_with(c, remaps, |id| component(remaps, id));
    }
    let at = c.at();
    c.seek(rest)?;
    c.cut(at)?;
    let mut extent = extent;
    let item = u32::try_from(read_var_int(&mut extent)?).map_err(|_| malformed())?;
    c.put_encoded(&VarInt(PRESENT.into()))?;
    c.put_encoded(&VarInt(native_item(remaps, item)?))?;
    c.put_encoded(&VarInt(0))?;
    c.put_encoded(&VarInt(0))?;
    c.put_encoded(&VarInt(0))?;
    session.counters.resynced = session.counters.resynced.saturating_add(1);
    Ok(())
}

fn never_matches(mut claim: &[u8]) -> Result<bool, TranslateError> {
    read_var_int(&mut claim)?;
    read_var_int(&mut claim)?;
    let mut never = false;
    for _ in 0..entry_count(&mut claim)? {
        let component = read_var_int(&mut claim)?;
        take(&mut claim, 4)?;
        never |= is_component(component, older::data_component_type::MAP_COLOR)
            || is_component(component, older::data_component_type::TRIM)
            || is_component(component, older::data_component_type::INSTRUMENT)
            || is_component(component, older::data_component_type::BLOCK_ENTITY_DATA)
            || is_component(component, older::data_component_type::ENTITY_DATA)
            || is_component(component, older::data_component_type::BUCKET_ENTITY_DATA);
    }
    for _ in 0..entry_count(&mut claim)? {
        let component = read_var_int(&mut claim)?;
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
