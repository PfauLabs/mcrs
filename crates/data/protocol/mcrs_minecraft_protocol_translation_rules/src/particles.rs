use crate::stack::Stacks;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_layout::{ParticleOptions, ParticleTable};
use mcrs_minecraft_protocol_translation_core::{
    Editor, MALFORMED, Remap, TranslateError, sound_holder,
};
use mcrs_minecraft_protocol_translation_core::{Edits, Records};

pub fn particle_options(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    table: &ParticleTable,
    id: u32,
    stack: impl FnOnce(&mut Stacks<'_>, &mut Editor<'_, '_>) -> Result<(), TranslateError>,
) -> Result<(), TranslateError> {
    let Some(options) = table.options(id) else {
        return Ok(());
    };
    match options {
        ParticleOptions::BlockState => e.map_var_int(&stacks.remaps().block_state).map(drop),
        ParticleOptions::Stack => stack(stacks, e),
        ParticleOptions::Fixed(len) => e.bytes(len).map(drop),
        ParticleOptions::VarInt => e.read::<VarInt>().map(drop),
        ParticleOptions::Vibration => {
            match e.read::<VarInt>()?.value().0 {
                0 => {
                    e.bytes(8)?;
                }
                1 => {
                    e.read::<VarInt>()?;
                    e.bytes(4)?;
                }
                _ => return Err(MALFORMED),
            }
            e.read::<VarInt>().map(drop)
        }
        ParticleOptions::Trail => {
            e.bytes(28)?;
            e.read::<VarInt>().map(drop)
        }
    }
}

pub fn map_particle(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    table: &ParticleTable,
    stack: impl FnOnce(&mut Stacks<'_>, &mut Editor<'_, '_>) -> Result<(), TranslateError>,
) -> Result<(), TranslateError> {
    map_particle_with(stacks, e, |stacks, e, id| {
        particle_options(stacks, e, table, id, stack)
    })
}

pub fn map_particle_with(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    options: impl FnOnce(&mut Stacks<'_>, &mut Editor<'_, '_>, u32) -> Result<(), TranslateError>,
) -> Result<(), TranslateError> {
    let field = e.read::<VarInt>()?;
    let id = u32::try_from(field.value().0).map_err(|_| MALFORMED)?;
    let mapped = stacks.remaps().particle_type.wire(id)?;
    if mapped != field.value().0 {
        e.replace(&field, &VarInt(mapped))?;
    }
    options(stacks, e, id)
}

pub fn map_level_particles(
    stacks: &mut Stacks<'_>,
    edits: &mut Edits,
    target: i32,
    head: usize,
    body: &[u8],
    out: &mut Records<'_>,
    particle: impl FnOnce(&mut Stacks<'_>, &mut Editor<'_, '_>) -> Result<(), TranslateError>,
) -> Result<(), TranslateError> {
    out.edit(edits, target, body, |e| {
        e.bytes(head)?;
        particle(stacks, e)?;
        if !e.rest().is_empty() {
            return Err(MALFORMED);
        }
        Ok(())
    })
}

pub fn map_sound(e: &mut Editor<'_, '_>, remap: &Remap) -> Result<(), TranslateError> {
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
    e.replace(&holder, &sound_holder(remap, id)?)
}
