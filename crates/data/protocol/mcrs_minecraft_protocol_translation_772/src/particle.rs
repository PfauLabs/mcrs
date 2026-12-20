use mcrs_minecraft_protocol_translation_core::ids::v772::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{Editor, Edits, Records, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{
    ParticleOptions, map_level_particles, map_particle, particle_options,
};
use mcrs_minecraft_protocol_translation_stack::Stacks;

use crate::registry_ids::v773::particle_type as newer;
use crate::stack;

const COLOUR: usize = 4;
const COLOUR_AND_POWER: usize = 8;
const DUST_COLOR_TRANSITION: usize = 12;

pub(crate) fn level_particles(
    stacks: &mut Stacks<'_>,
    edits: &mut Edits,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    map_level_particles(stacks, edits, target::LEVEL_PARTICLES, body, out, particle)
}

pub(crate) fn particle(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    map_particle(stacks, e, options)
}

fn options(stacks: &mut Stacks<'_>, e: &mut Editor<'_, '_>, id: u32) -> Result<(), TranslateError> {
    let down = stacks.remaps();
    match id {
        newer::BLOCK
        | newer::BLOCK_MARKER
        | newer::FALLING_DUST
        | newer::DUST_PILLAR
        | newer::BLOCK_CRUMBLE => e.map_var_int(&down.block_state).map(drop),
        newer::ITEM => stack::down(stacks, e),
        newer::DRAGON_BREATH | newer::FLASH => removed_options(stacks, e, COLOUR),
        newer::EFFECT | newer::INSTANT_EFFECT => removed_options(stacks, e, COLOUR_AND_POWER),
        newer::ENTITY_EFFECT | newer::TINTED_LEAVES | newer::SCULK_CHARGE => {
            particle_options(e, ParticleOptions::Fixed(COLOUR))
        }
        newer::DUST => particle_options(e, ParticleOptions::Fixed(COLOUR_AND_POWER)),
        newer::DUST_COLOR_TRANSITION => {
            particle_options(e, ParticleOptions::Fixed(DUST_COLOR_TRANSITION))
        }
        newer::SHRIEK => particle_options(e, ParticleOptions::VarInt),
        newer::VIBRATION => particle_options(e, ParticleOptions::Vibration),
        newer::TRAIL => particle_options(e, ParticleOptions::Trail),
        _ => Ok(()),
    }
}

fn removed_options(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
    len: usize,
) -> Result<(), TranslateError> {
    let options = e.bytes(len)?;
    e.remove(&options)?;
    stacks.count(1);
    Ok(())
}
