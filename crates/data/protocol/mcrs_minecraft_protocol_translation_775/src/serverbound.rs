use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::configuration::ServerboundSelectKnownPacks;
use mcrs_minecraft_protocol_translation_core::ids::{v775, v776};
use mcrs_minecraft_protocol_translation_core::{
    Edits, Frame, HopContext, Malformed, Phase, Records, Remaps, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::map_claim_with;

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
        v775::play_serverbound::CONTAINER_CLICK => container_click(
            &hop.up,
            &mut session.edits,
            v776::play_serverbound::CONTAINER_CLICK,
            frame.body,
            out,
        )
        .map(|()| true),
        v775::play_serverbound::DEBUG_SUBSCRIPTION_REQUEST => {
            debug_subscriptions(&mut session.edits, frame.body, out).map(|()| true)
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
    let entity = VarInt::decode(&mut input).map_err(|_| malformed())?.0;
    if !input.is_empty() {
        return Err(malformed());
    }
    match entity.checked_add(1).filter(|_| entity >= 0) {
        Some(action) => out.edit(
            &mut session.edits,
            v776::play_serverbound::SPECTATOR_ACTION,
            &[],
            |e| {
                let here = e.here();
                e.insert(&here, &VarInt(action))
            },
        )?,
        None => session.count_drop(),
    }
    Ok(true)
}

pub fn container_click(
    remaps: &Remaps,
    edits: &mut Edits,
    target: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let component = |id| remaps.data_component_type.wire(id);
    out.edit(edits, target, body, |e| {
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
            map_claim_with(e, remaps, component)?;
        }
        map_claim_with(e, remaps, component)?;
        if e.rest().is_empty() {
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
    out.edit(
        &mut session.edits,
        v776::configuration_serverbound::SELECT_KNOWN_PACKS,
        &[],
        |e| {
            let here = e.here();
            e.insert(&here, &VarInt(0))
        },
    )?;
    session.count_pruned(u64::try_from(answer.known_packs.len()).unwrap_or(u64::MAX));
    Ok(())
}

fn debug_subscriptions(
    edits: &mut Edits,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    let mut input = body;
    let count = VarInt::decode(&mut input).map_err(|_| malformed())?.0;
    if count < 0 {
        return Err(malformed());
    }
    let mut kept = [0_i32; SUBSCRIPTIONS];
    let mut seen = 0_u16;
    let mut len = 0_usize;
    for _ in 0..count {
        let id = VarInt::decode(&mut input).map_err(|_| malformed())?.0;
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
    out.edit(
        edits,
        v776::play_serverbound::DEBUG_SUBSCRIPTION_REQUEST,
        &[],
        |e| {
            let here = e.here();
            e.insert(
                &here,
                &VarInt(i32::try_from(len).map_err(|_| TranslateError::Internal)?),
            )?;
            ids.iter().try_for_each(|id| e.insert(&here, &VarInt(*id)))
        },
    )
}
