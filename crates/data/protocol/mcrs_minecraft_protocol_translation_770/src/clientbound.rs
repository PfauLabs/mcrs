use alloc::string::String;

use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_translation_core::{
    EXPLOSION_CENTER_BYTES, Editor, Frame, HopContext, KNOCKBACK_BYTES, MALFORMED, SoundHolder,
    TranslateError, sound_holder,
};
use mcrs_minecraft_protocol_translation_rules::{
    Ctx, Handled, OptionsLoss, Stacks, map_particle, same_key, substitute_key,
};

use crate::data::KEY_SUBSTITUTES;
use crate::stack;
use crate::state::State;

const ITEM: &str = "minecraft:item";
const UI_SOURCE: i32 = 10;
const MASTER_SOURCE: i32 = 0;
const STOPS_SOURCE: u8 = 1;
const STOPS_SOUND: u8 = 2;

fn holder(hop: &HopContext, e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let field = e.read::<VarInt>()?;
    let Some(id) = field.value().0.checked_sub(1).filter(|id| *id >= 0) else {
        key(e)?;
        if e.read::<u8>()?.value() != &0 {
            e.bytes(4)?;
        }
        return Ok(());
    };
    let id = u32::try_from(id).map_err(|_| MALFORMED)?;
    let mapped = sound_holder(&hop.down.sound_event, id)?;
    if mapped != SoundHolder::Id(field.value().0) {
        e.replace(&field, &mapped)?;
    }
    Ok(())
}

fn key(e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let field = e.read::<&str>()?;
    let mut mapped = String::from(*field.value());
    substitute_key(&KEY_SUBSTITUTES, &mut mapped);
    if mapped != *field.value() {
        e.replace(&field, &mapped.as_str())?;
    }
    Ok(())
}

fn source(e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let field = e.read::<VarInt>()?;
    if field.value().0 == UI_SOURCE {
        e.replace_var_int(&field, MASTER_SOURCE)?;
    }
    Ok(())
}

pub(crate) fn sound(c: &mut Ctx<'_, State>, frame: Frame<'_>) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    let hop = c.hop;
    c.out
        .edit_changed(&mut c.session.edits, target, frame.body, |e| {
            holder(hop, e)?;
            source(e)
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
                source(e)?;
            }
            if flags & STOPS_SOUND != 0 {
                key(e)?;
            }
            Ok(())
        })
        .map(Handled::edited)
}

pub(crate) fn explosion(
    hop: &HopContext,
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    e.bytes(EXPLOSION_CENTER_BYTES)?;
    if *e.read::<u8>()?.value() != 0 {
        e.bytes(KNOCKBACK_BYTES)?;
    }
    map_particle(stacks, e, stack::down, OptionsLoss::Counted)?;
    holder(hop, e)?;
    if !e.rest().is_empty() {
        return Err(MALFORMED);
    }
    Ok(())
}

pub(crate) fn cooldown(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    let mut input = frame.body;
    let group = <&str>::decode(&mut input).map_err(|_| MALFORMED)?;
    let Some(row) = KEY_SUBSTITUTES
        .iter()
        .find(|row| row.registry == ITEM && same_key(row.key, group))
    else {
        return Ok(Handled::Pass);
    };
    c.out.edit(&mut c.session.edits, target, frame.body, |e| {
        let field = e.read::<&str>()?;
        e.replace(&field, &row.substitute)?;
        e.read::<VarInt>().map(drop)
    })?;
    Ok(Handled::Done)
}
