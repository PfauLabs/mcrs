use mcrs_minecraft_core::Look;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::PositionFlag;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundPlayerPosition;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_serverbound::Position;
use mcrs_minecraft_protocol_serverbound::action_id::{
    DROP_ITEM_776, DROP_STACK_776, LAST_ACTION_776, SIGN_BACK_776, SIGN_FRONT_776,
};
use mcrs_minecraft_protocol_serverbound::packet_ids::v777 as serverbound_v777;
use mcrs_minecraft_protocol_serverbound::serverbound::{
    ServerboundMovePlayerPosRot, ServerboundMovePlayerRot,
};
use mcrs_minecraft_protocol_translation_core::{
    Frame, MALFORMED, Records, Remaps, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::Ctx;
use mcrs_minecraft_protocol_translation_rules::Handled;
use mcrs_minecraft_protocol_translation_rules::{container_click_with, entry_count};

use crate::renames;
use crate::state::State;
use mcrs_minecraft_item_component_key::data_component_type_keys::{
    DataComponentType, MAP_COLOR_776,
};

const SWING_WINDOW_TICKS: u8 = 3;
const SIGN_LINES: usize = 4;
const POSITION_LEN: usize = 8;

pub(crate) fn accept_teleportation_packet(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let teleport_id = whole::<VarInt>(frame.body)?.0;
    let inbound = &mut c.state.inbound;
    inbound.answers_due = inbound.answers_due.saturating_add(1);
    if inbound.held_accept.replace(teleport_id).is_some() {
        c.session.count_drop();
    }
    Ok(Handled::Done)
}

pub(crate) fn move_player_pos_rot(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let answer = whole::<ServerboundMovePlayerPosRot>(frame.body)?;
    let inbound = &mut c.state.inbound;
    inbound.look = answer.look;
    let Some(answers_due) = inbound.answers_due.checked_sub(1) else {
        return Ok(Handled::Pass);
    };
    inbound.answers_due = answers_due;
    if answers_due > 0 {
        return Ok(Handled::Done);
    }
    let Some(teleport_id) = inbound.held_accept.take() else {
        return Ok(Handled::Done);
    };
    let position = destination(c.session, teleport_id)
        .map_or(answer.position, |teleport| teleport.position.into());
    accept_teleportation(teleport_id, position, answer.look, &mut c.out)?;
    Ok(Handled::Done)
}

pub(crate) fn move_player_rot(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    c.state.inbound.look = whole::<ServerboundMovePlayerRot>(frame.body)?.look;
    Ok(Handled::Pass)
}

pub(crate) fn client_tick_end(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let inbound = &mut c.state.inbound;
    inbound.ticks_since_use = inbound.ticks_since_use.saturating_add(1);
    let Some(teleport_id) = inbound.held_accept.take() else {
        return Ok(Handled::Pass);
    };
    let Some(teleport) = destination(c.session, teleport_id) else {
        c.session.count_drop();
        return Ok(Handled::Pass);
    };
    inbound.look = teleport.flags.resolve_look(inbound.look, teleport.look);
    let position = teleport.position.into();
    accept_teleportation(teleport_id, position, inbound.look, &mut c.out)?;
    c.out.copy(
        serverbound_v777::play_serverbound::CLIENT_TICK_END,
        frame.body,
    )?;
    Ok(Handled::Done)
}

fn destination(session: &SessionState, teleport_id: i32) -> Option<&ClientboundPlayerPosition> {
    let relative = [PositionFlag::X, PositionFlag::Y, PositionFlag::Z];
    session.teleport.get().as_ref().filter(|teleport| {
        teleport.teleport_id.0 == teleport_id
            && !relative.iter().any(|flag| teleport.flags.contains(*flag))
    })
}

fn whole<'a, T: Decode<'a>>(body: &'a [u8]) -> Result<T, TranslateError> {
    let mut input = body;
    let packet = T::decode(&mut input).map_err(|_| MALFORMED)?;
    if input.is_empty() {
        Ok(packet)
    } else {
        Err(MALFORMED)
    }
}

pub(crate) fn used(c: &mut Ctx<'_, State>, _: Frame<'_>) -> Result<Handled, TranslateError> {
    c.state.inbound.ticks_since_use = 0;
    Ok(Handled::Pass)
}

pub(crate) fn sign_update_packet(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    sign_update(frame.body, &mut c.out).map(|()| Handled::Done)
}

fn accept_teleportation(
    teleport_id: i32,
    position: Position,
    look: Look,
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    out.edit(
        serverbound_v777::play_serverbound::ACCEPT_TELEPORTATION,
        &[],
        |e| {
            let here = e.here();
            e.insert(&here, &(VarInt(teleport_id), position, look))
        },
    )
}

pub(crate) fn swing(c: &mut Ctx<'_, State>, frame: Frame<'_>) -> Result<Handled, TranslateError> {
    let out = &mut c.out;
    let mut input = frame.body;
    let hand = Hand::decode(&mut input).map_err(|_| MALFORMED)?;
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    if hand == Hand::Main && c.state.inbound.ticks_since_use >= SWING_WINDOW_TICKS {
        out.edit(serverbound_v777::play_serverbound::PUNCH, &[], |_| Ok(()))?;
    }
    Ok(Handled::Done)
}

pub(crate) fn player_action(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let (out, body) = (&mut c.out, frame.body);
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
        serverbound_v777::play_serverbound::PLAYER_ACTION,
        body,
        |e| {
            let field = e.read::<VarInt>()?;
            e.replace(&field, &VarInt(action.saturating_add(1)))
        },
    )?;
    Ok(Handled::Done)
}

fn sign_update(body: &[u8], out: &mut Records<'_>) -> Result<(), TranslateError> {
    out.edit(serverbound_v777::play_serverbound::SIGN_UPDATE, body, |e| {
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
    })
}

pub(crate) fn container_click(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    container_click_with(c, frame, never_matches, component)
}

fn never_matches(remaps: &Remaps, mut claim: &[u8]) -> Result<bool, TranslateError> {
    VarInt::decode(&mut claim).map_err(|_| MALFORMED)?;
    VarInt::decode(&mut claim).map_err(|_| MALFORMED)?;
    let mut never = false;
    for _ in 0..entry_count(&mut claim)? {
        let component = VarInt::decode(&mut claim).map_err(|_| MALFORMED)?.0;
        claim = claim.get(4..).ok_or(MALFORMED)?;
        never |= never_component(remaps, component);
    }
    for _ in 0..entry_count(&mut claim)? {
        let component = VarInt::decode(&mut claim).map_err(|_| MALFORMED)?.0;
        never |= u32::try_from(component) == Ok(MAP_COLOR_776);
    }
    Ok(never)
}

fn never_component(remaps: &Remaps, id: i32) -> bool {
    let Ok(id) = u32::try_from(id) else {
        return false;
    };
    id == MAP_COLOR_776
        || matches!(
            remaps
                .from
                .data_component_types
                .and_then(|order| order.key(id)),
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
    if let Some(newer) = renames::newer_component(remaps.from, id) {
        return remaps
            .to
            .data_component_types
            .and_then(|order| order.id(newer))
            .and_then(|id| i32::try_from(id).ok())
            .ok_or(TranslateError::Internal);
    }
    remaps.data_component_type.wire(id)
}
