use mcrs_minecraft_protocol::RawBytes;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::nbt::WireNbt;

use mcrs_minecraft_protocol_clientbound::packet_ids::v775::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{Editor, Frame, MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::map_explosion;
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, Stacks, add_entity};

use crate::body::HOVERS;
use crate::particle;

const TEAM_ADD: u8 = 0;
const TEAM_CHANGE: u8 = 2;
const NO_COLOUR: i32 = 21;

pub(crate) fn login(c: &mut Ctx<'_, ()>, frame: Frame<'_>) -> Result<Handled, TranslateError> {
    c.session.dimensions.enter_login(frame.body)?;
    let head = frame.body.len().checked_sub(2).ok_or(MALFORMED)?;
    c.out
        .edit(&mut c.session.edits, target::LOGIN, frame.body, |e| {
            e.bytes(head)?;
            let removed = e.bytes(1)?;
            e.remove(&removed)
        })
        .map(|()| Handled::Done)
}

pub(crate) fn respawn(c: &mut Ctx<'_, ()>, frame: Frame<'_>) -> Result<Handled, TranslateError> {
    c.session.dimensions.enter_respawn(frame.body)?;
    Ok(Handled::Pass)
}

pub(crate) fn player_team(
    c: &mut Ctx<'_, ()>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let mut degraded = 0u64;
    c.out.edit(
        &mut c.session.edits,
        target::SET_PLAYER_TEAM,
        frame.body,
        |e| {
            degraded = team(e)?;
            Ok(())
        },
    )?;
    c.session.count_degraded(degraded);
    Ok(Handled::Done)
}

pub(crate) fn add_entity_packet(
    c: &mut Ctx<'_, ()>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    add_entity(
        &c.hop.down,
        &mut c.session.edits,
        target::ADD_ENTITY,
        |_| None,
        frame.body,
        &mut c.out,
    )
    .map(|_| Handled::Done)
}

pub(crate) fn explosion(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    map_explosion(stacks, e, particle::particle)
}

fn team(e: &mut Editor<'_, '_>) -> Result<u64, TranslateError> {
    e.read::<&[u8]>()?;
    let method = *e.read::<u8>()?.value();
    if method != TEAM_ADD && method != TEAM_CHANGE {
        return Ok(0);
    }
    let name = e.read::<WireNbt>()?;
    let mut dropped = HOVERS.text(e, &name)?;
    let affixes = e.here();
    let prefix = e.read::<WireNbt>()?;
    dropped = dropped.saturating_add(HOVERS.text(e, &prefix)?);
    let suffix = e.read::<WireNbt>()?;
    dropped = dropped.saturating_add(HOVERS.text(e, &suffix)?);
    let tail = e.span(|e| {
        let rules = e.span(|e| {
            e.read::<VarInt>()?;
            e.read::<VarInt>().map(drop)
        })?;
        let colour = if *e.read::<u8>()?.value() == 0 {
            NO_COLOUR
        } else {
            e.read::<VarInt>()?.value().0
        };
        let options = e.bytes(1)?;
        Ok((rules.bytes(), colour, *options.value()))
    })?;
    let (rules, colour, options) = *tail.value();
    e.insert(
        &affixes,
        &(RawBytes(options), RawBytes(rules), VarInt(colour)),
    )?;
    e.remove(&tail)?;
    Ok(dropped)
}
