use mcrs_minecraft_protocol::RawBytes;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol::nbt::WireNbt;

use mcrs_minecraft_protocol_clientbound::packet_ids::v775::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{Editor, Frame, MALFORMED, TranslateError};
use mcrs_minecraft_protocol_translation_rules::map_sound;
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, Stacks, add_entity};

use crate::body::HOVERS;
use crate::particle;
use mcrs_minecraft_entity_type_key::entity_type_keys::{ENTITY_TYPE_776, EntityType};

const ATTRIBUTE: &str = "minecraft:attribute";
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
        ENTITY_TYPE_776
            .id(EntityType::FallingBlock)
            .ok_or(TranslateError::Internal)?,
        frame.body,
        &mut c.out,
    )
    .map(|()| Handled::Done)
}

pub(crate) fn explosion(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    e.bytes(32)?;
    if *e.read::<u8>()?.value() != 0 {
        e.bytes(24)?;
    }
    particle::particle(stacks, e)?;
    map_sound(stacks, e)?;
    let block_particles = e.read::<VarInt>()?.value().0;
    for _ in 0..block_particles {
        particle::particle(stacks, e)?;
        e.bytes(8)?;
        e.read::<VarInt>()?;
    }
    if !e.rest().is_empty() {
        return Err(MALFORMED);
    }
    Ok(())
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

pub(crate) fn update_attributes(
    c: &mut Ctx<'_, ()>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let (hop, session, out, body) = (c.hop, &mut *c.session, &mut c.out, frame.body);
    let attribute = hop.down.registry(ATTRIBUTE)?;
    let start = out.buf.len();
    let mut removed = 0u64;
    let mut kept = 0u32;
    out.edit(&mut session.edits, target::UPDATE_ATTRIBUTES, body, |e| {
        e.read::<VarInt>()?;
        let count = e.read::<VarInt>()?;
        for _ in 0..count.value().0 {
            let entry = e.span(|e| {
                let field = e.read::<VarInt>()?;
                let id = u32::try_from(field.value().0).map_err(|_| MALFORMED)?;
                let mapped = attribute.get(id);
                if let Some(mapped) = mapped {
                    let mapped = i32::try_from(mapped).map_err(|_| TranslateError::Internal)?;
                    e.replace_var_int(&field, mapped)?;
                }
                e.bytes(8)?;
                let modifiers = e.read::<VarInt>()?.value().0;
                for _ in 0..modifiers {
                    e.read::<&[u8]>()?;
                    e.bytes(8)?;
                    e.read::<VarInt>()?;
                }
                Ok(mapped.is_some())
            })?;
            if *entry.value() {
                kept = kept.saturating_add(1);
            } else {
                e.remove(&entry)?;
                removed = removed.saturating_add(1);
            }
        }
        e.recount(&count, kept)
    })?;
    if removed > 0 && kept == 0 {
        out.buf.truncate(start);
        session.count_drop();
    } else {
        session.count_degraded(removed);
    }
    Ok(Handled::Done)
}
