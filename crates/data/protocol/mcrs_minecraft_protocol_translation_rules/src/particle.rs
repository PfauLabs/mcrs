use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_core::{Editor, Edits, MALFORMED, Records, TranslateError};
use mcrs_minecraft_protocol_translation_stack::Stacks;

const LEVEL_PARTICLES_HEAD: usize = 46;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleOptions {
    Fixed(usize),
    VarInt,
    Vibration,
    Trail,
}

pub fn particle_options(
    e: &mut Editor<'_, '_>,
    options: ParticleOptions,
) -> Result<(), TranslateError> {
    match options {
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
    body: &[u8],
    out: &mut Records<'_>,
    particle: impl FnOnce(&mut Stacks<'_>, &mut Editor<'_, '_>) -> Result<(), TranslateError>,
) -> Result<(), TranslateError> {
    out.edit(edits, target, body, |e| {
        e.bytes(LEVEL_PARTICLES_HEAD)?;
        particle(stacks, e)?;
        if !e.rest().is_empty() {
            return Err(MALFORMED);
        }
        Ok(())
    })
}
