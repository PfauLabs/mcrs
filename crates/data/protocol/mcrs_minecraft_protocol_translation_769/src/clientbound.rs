use mcrs_minecraft_protocol::nbt::WireNbt;
use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_translation_core::{Editor, Frame, MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{
    Ctx, Handled, sound_holder_field, sound_key_field, walk_after_leading_var_int,
};

use crate::data::KEY_SUBSTITUTES;
use crate::saved::HOVERS;
use crate::stack::RULES;
use crate::state::State;

const STOPS_SOURCE: u8 = 1;
const STOPS_SOUND: u8 = 2;
const ADD_TEAM: u8 = 0;
const CHANGE_TEAM: u8 = 2;
const VISIBILITY: [&str; 4] = ["always", "never", "hideForOtherTeams", "hideForOwnTeam"];
const COLLISION: [&str; 4] = ["always", "never", "pushOtherTeams", "pushOwnTeam"];

pub(crate) fn sound(c: &mut Ctx<'_, State>, frame: Frame<'_>) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    let hop = c.hop;
    c.out
        .edit_changed(&mut c.session.edits, target, frame.body, |e| {
            sound_holder_field(hop, &KEY_SUBSTITUTES, e)
        })
        .map(Handled::edited)
}

pub(crate) fn stop_sound(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    c.out
        .edit_changed(&mut c.session.edits, target, frame.body, |e| {
            let flags = *e.read::<u8>()?.value();
            if flags & STOPS_SOURCE != 0 {
                e.read::<VarInt>()?;
            }
            if flags & STOPS_SOUND != 0 {
                sound_key_field(&KEY_SUBSTITUTES, e)?;
            }
            Ok(())
        })
        .map(Handled::edited)
}

pub(crate) fn player_chat(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    walk_after_leading_var_int(c, frame, &HOVERS, &RULES)
}

pub(crate) fn player_team(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    let mut input = frame.body;
    <&str>::decode(&mut input).map_err(|_| MALFORMED)?;
    let method = u8::decode(&mut input).map_err(|_| MALFORMED)?;
    if method != ADD_TEAM && method != CHANGE_TEAM {
        return Ok(Handled::Pass);
    }
    let mut degraded = 0u64;
    c.out.edit(&mut c.session.edits, target, frame.body, |e| {
        e.read::<&str>()?;
        e.read::<u8>()?;
        degraded = degraded.saturating_add(text(e)?);
        e.read::<u8>()?;
        rule(e, &VISIBILITY)?;
        rule(e, &COLLISION)?;
        e.read::<VarInt>()?;
        degraded = degraded.saturating_add(text(e)?);
        degraded = degraded.saturating_add(text(e)?);
        Ok(())
    })?;
    c.session.count_degraded(degraded);
    Ok(Handled::Done)
}

fn text(e: &mut Editor<'_, '_>) -> Result<u64, TranslateError> {
    let field = e.read::<WireNbt>()?;
    HOVERS.text(e, &field)
}

fn rule(e: &mut Editor<'_, '_>, names: &[&str]) -> Result<(), TranslateError> {
    let field = e.read::<VarInt>()?;
    let name = usize::try_from(field.value().0)
        .ok()
        .and_then(|id| names.get(id))
        .ok_or(MALFORMED)?;
    e.replace(&field, name)
}
