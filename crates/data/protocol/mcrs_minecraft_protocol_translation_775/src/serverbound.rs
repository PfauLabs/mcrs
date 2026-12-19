use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::configuration::ServerboundSelectKnownPacks;
use mcrs_minecraft_protocol_translation_core::ids::{v775, v776};
use mcrs_minecraft_protocol_translation_core::{
    Frame, HopContext, Malformed, Phase, Records, Remaps, SessionState, TranslateError, map_claim,
    read_var_int,
};

const SUBSCRIPTIONS: usize = 16;
const MAX_KNOWN_PACKS: usize = 64;
const CLICK_SLOT_LEN: usize = 3;
const SLOT_LEN: usize = 2;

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
    if phase == Phase::Configuration
        && frame.id == v775::configuration_serverbound::SELECT_KNOWN_PACKS
    {
        return no_known_packs(session, frame.body, out).map(|()| true);
    }
    if phase != Phase::Game {
        return Ok(false);
    }
    match frame.id {
        v775::play_serverbound::SPECTATE_ENTITY => spectate(session, frame.body, out),
        v775::play_serverbound::CONTAINER_CLICK => {
            container_click(&hop.up, frame.body, out).map(|()| true)
        }
        v775::play_serverbound::DEBUG_SUBSCRIPTION_REQUEST => {
            debug_subscriptions(frame.body, out).map(|()| true)
        }
        _ => Ok(false),
    }
}

fn spectate(
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut input = body;
    let entity = read_var_int(&mut input)?;
    if !input.is_empty() {
        return Err(malformed());
    }
    match entity.checked_add(1).filter(|_| entity >= 0) {
        Some(action) => out.packet(v776::play_serverbound::SPECTATOR_ACTION, |bytes| {
            bytes.put_encoded(&VarInt(action))
        })?,
        None => session.count_drop(),
    }
    Ok(true)
}

fn container_click(
    remaps: &Remaps,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    out.rewrite(v776::play_serverbound::CONTAINER_CLICK, body, |c| {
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
            map_claim(c, remaps)?;
        }
        map_claim(c, remaps)?;
        if c.rest().is_empty() {
            Ok(())
        } else {
            Err(malformed())
        }
    })
}

fn no_known_packs(
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let mut input = body;
    let answer = ServerboundSelectKnownPacks::decode(&mut input).map_err(|_| malformed())?;
    if !input.is_empty() || answer.known_packs.len() > MAX_KNOWN_PACKS {
        return Err(malformed());
    }
    out.packet(
        v776::configuration_serverbound::SELECT_KNOWN_PACKS,
        |bytes| bytes.put_encoded(&VarInt(0)),
    )?;
    session.count_pruned(u64::try_from(answer.known_packs.len()).unwrap_or(u64::MAX));
    Ok(())
}

fn debug_subscriptions(body: &[u8], out: &mut Records<'_>) -> Result<(), TranslateError> {
    let mut input = body;
    let count = read_var_int(&mut input)?;
    if count < 0 {
        return Err(malformed());
    }
    let mut kept = [0_i32; SUBSCRIPTIONS];
    let mut seen = 0_u16;
    let mut len = 0_usize;
    for _ in 0..count {
        let id = read_var_int(&mut input)?;
        let bit = u32::try_from(id)
            .ok()
            .and_then(|id| 1_u16.checked_shl(id))
            .ok_or_else(malformed)?;
        if seen & bit != 0 {
            continue;
        }
        seen |= bit;
        *kept.get_mut(len).ok_or(TranslateError::Internal)? = id;
        len = len.checked_add(1).ok_or(TranslateError::Internal)?;
    }
    if !input.is_empty() {
        return Err(malformed());
    }
    let ids = kept.get(..len).ok_or(TranslateError::Internal)?;
    out.packet(
        v776::play_serverbound::DEBUG_SUBSCRIPTION_REQUEST,
        |bytes| {
            bytes.put_encoded(&VarInt(
                i32::try_from(len).map_err(|_| TranslateError::Internal)?,
            ))?;
            ids.iter()
                .try_for_each(|id| bytes.put_encoded(&VarInt(*id)))
        },
    )
}
