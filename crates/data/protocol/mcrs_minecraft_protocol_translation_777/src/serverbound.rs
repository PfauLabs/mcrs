use crate::data::registry_ids::v778 as registry;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::configuration::ServerboundSelectKnownPacks;

use crate::stack::{hashed_stack_up, stack_up};
use mcrs_minecraft_protocol_translation_core::ids::{v777, v778};
use mcrs_minecraft_protocol_translation_core::{
    Cursor, Frame, HopContext, Phase, Records, SessionState, read_var_int, take,
};
use mcrs_minecraft_protocol_translation_core::{MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_core::{Remaps, entry_count, hashed_extent};

const SWAP_ITEM_WITH_OFFHAND_777: i32 = 7;
const STAB_777: i32 = 8;
const SWAP_ITEM_WITH_OFFHAND_778: i32 = 8;
const STAB_778: i32 = 9;

const UNSAFE_VALUES: [u16; 2] = [
    registry::data_component_type::CONSUMABLE,
    registry::data_component_type::EQUIPPABLE,
];

const ABSENT: u8 = 0;
const PRESENT: u8 = 1;

pub(crate) fn up(
    hop: &HopContext,
    session: &mut SessionState,
    phase: Phase,
    frame: Frame<'_>,
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let body = frame.body;
    if phase == Phase::Configuration {
        if frame.id != v777::configuration_serverbound::SELECT_KNOWN_PACKS {
            return Ok(false);
        }
        no_known_packs(body, out)?;
        return Ok(true);
    }
    if phase != Phase::Game {
        return Ok(false);
    }
    match frame.id {
        v777::play_serverbound::PLAYER_ACTION => player_action(body, out),
        v777::play_serverbound::SET_CREATIVE_MODE_SLOT => out
            .rewrite(v778::play_serverbound::SET_CREATIVE_MODE_SLOT, body, |c| {
                c.bytes(2)?;
                stack_up(&hop.up, c)
            })
            .map(|()| true),
        v777::play_serverbound::CONTAINER_CLICK => out
            .rewrite(v778::play_serverbound::CONTAINER_CLICK, body, |c| {
                container_click(&hop.up, session, c)
            })
            .map(|()| true),
        _ => Ok(false),
    }
}

fn no_known_packs(body: &[u8], out: &mut Records<'_>) -> Result<(), TranslateError> {
    let mut input = body;
    ServerboundSelectKnownPacks::decode(&mut input).map_err(|_| MALFORMED)?;
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    out.packet(v778::configuration_serverbound::SELECT_KNOWN_PACKS, |buf| {
        buf.put_encoded(&VarInt(0))
    })
}

fn player_action(body: &[u8], out: &mut Records<'_>) -> Result<bool, TranslateError> {
    let action = match read_var_int(&mut &*body)? {
        0..SWAP_ITEM_WITH_OFFHAND_777 => return Ok(false),
        SWAP_ITEM_WITH_OFFHAND_777 => SWAP_ITEM_WITH_OFFHAND_778,
        STAB_777 => STAB_778,
        _ => return Err(MALFORMED),
    };
    out.rewrite(v778::play_serverbound::PLAYER_ACTION, body, |c| {
        let at = c.at();
        c.var_int()?;
        c.cut(at)?;
        c.put_encoded(&VarInt(action))
    })?;
    Ok(true)
}

fn container_click(
    remaps: &Remaps,
    session: &mut SessionState,
    c: &mut Cursor<'_, '_>,
) -> Result<(), TranslateError> {
    c.var_int()?;
    c.var_int()?;
    c.bytes(3)?;
    c.var_int()?;
    let changed = c.var_int()?;
    if changed < 0 {
        return Err(MALFORMED);
    }
    for _ in 0..changed {
        c.bytes(2)?;
        hashed_claim(session, remaps, c)?;
    }
    hashed_claim(session, remaps, c)
}

fn hashed_claim(
    session: &mut SessionState,
    remaps: &Remaps,
    c: &mut Cursor<'_, '_>,
) -> Result<(), TranslateError> {
    match c.array()? {
        [ABSENT] => return Ok(()),
        [PRESENT] => {}
        _ => return Err(MALFORMED),
    }
    let at = c.at();
    let mut rest = c.rest();
    let claim = hashed_extent(&mut rest)?;
    c.seek(rest)?;
    c.cut(at)?;
    if !has_unsafe_value(remaps, claim)? {
        let mut rest = claim;
        hashed_stack_up(remaps, &mut rest, c)?;
        if !rest.is_empty() {
            return Err(MALFORMED);
        }
        return Ok(());
    }
    c.put_encoded(&VarInt(never_match_item(remaps, claim)?))?;
    c.put_encoded(&VarInt(0))?;
    c.put_encoded(&VarInt(0))?;
    c.put_encoded(&VarInt(0))?;
    session.counters.resynced = session.counters.resynced.saturating_add(1);
    Ok(())
}

fn never_match_item(remaps: &Remaps, mut claim: &[u8]) -> Result<i32, TranslateError> {
    let item = u32::try_from(read_var_int(&mut claim)?).map_err(|_| MALFORMED)?;
    let native = remaps.item.map(item)?;
    i32::try_from(native).map_err(|_| TranslateError::Internal)
}

fn has_unsafe_value(remaps: &Remaps, mut claim: &[u8]) -> Result<bool, TranslateError> {
    read_var_int(&mut claim)?;
    read_var_int(&mut claim)?;
    for _ in 0..entry_count(&mut claim)? {
        let component = u32::try_from(read_var_int(&mut claim)?).ok();
        take(&mut claim, 4)?;
        let native = component.and_then(|component| remaps.data_component_type.get(component));
        if UNSAFE_VALUES
            .iter()
            .any(|unsafe_type| Some(u32::from(*unsafe_type)) == native)
        {
            return Ok(true);
        }
    }
    Ok(false)
}
