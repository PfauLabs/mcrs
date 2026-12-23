use crate::stack::{StackWalk, Stacks};
use crate::text::{KeySubstitute, substitute_key};
use alloc::string::String;
use mcrs_minecraft_particle::{OptionsForm, skip_options};
use mcrs_minecraft_particle_key::particle_type_keys::ParticleType;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_layout::Layouts;
use mcrs_minecraft_protocol_translation_core::{
    EXPLOSION_CENTER_BYTES, EXPLOSION_HEAD_BYTES, KNOCKBACK_BYTES,
};
use mcrs_minecraft_protocol_translation_core::{
    Editor, HopContext, MALFORMED, Part, SoundHolder, TranslateError, sound_holder,
};

fn key_of(layouts: &Layouts, id: u32) -> Option<ParticleType> {
    match layouts.particle_types {
        Some(order) => order.key(id),
        None => u16::try_from(id)
            .ok()
            .and_then(ParticleType::from_protocol_id),
    }
}

fn id_of(layouts: &Layouts, key: ParticleType) -> Option<u32> {
    match layouts.particle_types {
        Some(order) => order.id(key),
        None => u32::try_from(key.id().index()).ok(),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OptionsFate {
    Kept,
    Lost,
    GoWithKey,
}

fn options_fate(from: &Layouts, to: &Layouts, id: u32) -> Result<OptionsFate, TranslateError> {
    let table = to.particles.ok_or(TranslateError::Internal)?;
    Ok(match key_of(from, id).and_then(|key| id_of(to, key)) {
        None => OptionsFate::GoWithKey,
        Some(target) if table.form(target).is_none() => OptionsFate::Lost,
        Some(_) => OptionsFate::Kept,
    })
}

pub(crate) fn particle_options(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    id: u32,
    stack: impl FnOnce(&mut Stacks<'_>, &mut Editor<'_, '_>) -> Result<(), TranslateError>,
) -> Result<(), TranslateError> {
    let remaps = stacks.remaps();
    let (from, to) = (remaps.from, remaps.to);
    let table = from.particles.ok_or(TranslateError::Internal)?;
    let Some(form) = table.form(id) else {
        return Ok(());
    };
    let fate = options_fate(from, to, id)?;
    if fate == OptionsFate::Kept {
        return read_options(stacks, e, form, stack);
    }
    let options = e.span(|e| read_options(stacks, e, form, stack))?;
    e.remove(&options)?;
    if fate == OptionsFate::Lost {
        stacks.count(1);
    }
    Ok(())
}

fn read_options(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    form: OptionsForm,
    stack: impl FnOnce(&mut Stacks<'_>, &mut Editor<'_, '_>) -> Result<(), TranslateError>,
) -> Result<(), TranslateError> {
    match form {
        OptionsForm::BlockState => e.map_var_int(&stacks.remaps().block_state).map(drop),
        OptionsForm::Stack => stack(stacks, e),
        _ => {
            let mut rest = e.rest();
            let before = rest.len();
            skip_options(form, &mut rest).map_err(|_| MALFORMED)?;
            e.bytes(before - rest.len()).map(drop)
        }
    }
}

pub fn map_particle(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    stack: impl FnOnce(&mut Stacks<'_>, &mut Editor<'_, '_>) -> Result<(), TranslateError>,
) -> Result<(), TranslateError> {
    map_particle_with(stacks, e, |stacks, e, id| {
        particle_options(stacks, e, id, stack)
    })
}

pub(crate) fn map_particle_with(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    options: impl FnOnce(&mut Stacks<'_>, &mut Editor<'_, '_>, u32) -> Result<(), TranslateError>,
) -> Result<(), TranslateError> {
    let field = e.read::<VarInt>()?;
    let id = u32::try_from(field.value().0).map_err(|_| MALFORMED)?;
    let mapped = stacks.remaps().particle_type.wire(id)?;
    e.replace_var_int(&field, mapped)?;
    options(stacks, e, id)
}

pub fn map_sound(stacks: &mut Stacks<'_>, e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let holder = e.read::<VarInt>()?;
    if holder.value().0 == 0 {
        let length = e.length()?;
        e.bytes(*length.value())?;
        if e.read::<u8>()?.value() != &0 {
            e.bytes(4)?;
        }
        return Ok(());
    }
    let id = u32::try_from(holder.value().0.wrapping_sub(1)).map_err(|_| MALFORMED)?;
    let mapped = sound_holder(&stacks.remaps().sound_event, id)?;
    let direct = replace_holder(e, &holder, mapped)?;
    stacks.count(u64::from(direct));
    Ok(())
}

pub(crate) fn replace_holder<'a>(
    e: &mut Editor<'a, '_>,
    holder: &Part<'a, VarInt>,
    mapped: SoundHolder,
) -> Result<bool, TranslateError> {
    if mapped != SoundHolder::Id(holder.value().0) {
        e.replace(holder, &mapped)?;
    }
    Ok(matches!(mapped, SoundHolder::Direct(_)))
}

const BLOCK_PARTICLE_FACTOR_BYTES: usize = 2 * size_of::<f32>();

pub fn map_explosion(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    particle: impl Fn(&mut Stacks<'_>, &mut Editor<'_, '_>) -> Result<(), TranslateError>,
) -> Result<(), TranslateError> {
    e.bytes(EXPLOSION_HEAD_BYTES)?;
    if *e.read::<u8>()?.value() != 0 {
        e.bytes(KNOCKBACK_BYTES)?;
    }
    particle(stacks, e)?;
    map_sound(stacks, e)?;
    let block_particles = e.read::<VarInt>()?.value().0;
    for _ in 0..block_particles {
        particle(stacks, e)?;
        e.bytes(BLOCK_PARTICLE_FACTOR_BYTES)?;
        e.read::<VarInt>()?;
    }
    if !e.rest().is_empty() {
        return Err(MALFORMED);
    }
    Ok(())
}

pub(crate) fn sound_holder_field(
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

pub(crate) fn sound_key_field(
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

pub(crate) fn sound_source_field(
    e: &mut Editor<'_, '_>,
    source: impl Fn(i32) -> i32,
) -> Result<(), TranslateError> {
    let field = e.read::<VarInt>()?;
    let mapped = source(field.value().0);
    if mapped != field.value().0 {
        e.replace_var_int(&field, mapped)?;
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
    map_particle(stacks, e, walk)?;
    sound_holder_field(hop, table, e)?;
    if !e.rest().is_empty() {
        return Err(MALFORMED);
    }
    Ok(())
}
