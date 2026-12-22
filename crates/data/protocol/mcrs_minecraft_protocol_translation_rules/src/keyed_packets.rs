use alloc::string::String;

use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_translation_core::{
    EXPLOSION_CENTER_BYTES, Editor, Frame, HopContext, KNOCKBACK_BYTES, MALFORMED, SoundHolder,
    TranslateError, sound_holder,
};

use crate::{
    Ctx, Handled, KeySubstitute, OptionsLoss, StackWalk, Stacks, map_particle, same_key,
    substitute_key,
};

const ITEM: &str = "minecraft:item";

pub fn sound_holder_field(
    hop: &HopContext,
    table: &[KeySubstitute],
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let field = e.read::<VarInt>()?;
    let Some(id) = field.value().0.checked_sub(1).filter(|id| *id >= 0) else {
        sound_key_field(table, e)?;
        if e.read::<u8>()?.value() != &0 {
            e.bytes(size_of::<f32>())?;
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

pub fn sound_key_field(
    table: &[KeySubstitute],
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let field = e.read::<&str>()?;
    let mut mapped = String::from(*field.value());
    substitute_key(table, &mut mapped);
    if mapped != *field.value() {
        e.replace(&field, &mapped.as_str())?;
    }
    Ok(())
}

pub fn explosion_tail(
    hop: &HopContext,
    table: &[KeySubstitute],
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    walk: StackWalk,
) -> Result<(), TranslateError> {
    e.bytes(EXPLOSION_CENTER_BYTES)?;
    if *e.read::<u8>()?.value() != 0 {
        e.bytes(KNOCKBACK_BYTES)?;
    }
    map_particle(stacks, e, walk, OptionsLoss::Counted)?;
    sound_holder_field(hop, table, e)?;
    if !e.rest().is_empty() {
        return Err(MALFORMED);
    }
    Ok(())
}

pub fn item_cooldown<S>(
    c: &mut Ctx<'_, S>,
    frame: Frame<'_>,
    table: &[KeySubstitute],
) -> Result<Handled, TranslateError> {
    let target = c.target()?;
    let mut input = frame.body;
    let group = <&str>::decode(&mut input).map_err(|_| MALFORMED)?;
    let Some(row) = table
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
