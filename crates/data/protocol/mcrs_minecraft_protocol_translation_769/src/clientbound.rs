use mcrs_minecraft_protocol::nbt::WireNbt;
use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_translation_core::{Editor, Frame, MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, walk_after_leading_var_int};

use crate::saved::HOVERS;
use crate::stack::RULES;
use crate::state::State;

const ADD_TEAM: u8 = 0;
const CHANGE_TEAM: u8 = 2;
const VISIBILITY: [&str; 4] = ["always", "never", "hideForOtherTeams", "hideForOwnTeam"];
const COLLISION: [&str; 4] = ["always", "never", "pushOtherTeams", "pushOwnTeam"];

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
