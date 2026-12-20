use mcrs_minecraft_protocol_translation_core::ids::v775::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{Editor, Edits, Records, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{
    ParticleOptions, map_level_particles, map_particle, particle_options,
};
use mcrs_minecraft_protocol_translation_stack::Stacks;

use crate::registry_ids::v776::particle_type as newer;
use crate::stack;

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
        newer::GEYSER | newer::GEYSER_PLUME => removed_options(e, 4),
        newer::GEYSER_BASE | newer::GEYSER_POOF => removed_options(e, 8),
        newer::BLOCK
        | newer::BLOCK_MARKER
        | newer::FALLING_DUST
        | newer::DUST_PILLAR
        | newer::BLOCK_CRUMBLE => e.map_var_int(&down.block_state).map(drop),
        newer::ITEM => stack::down(stacks, e),
        newer::DRAGON_BREATH
        | newer::ENTITY_EFFECT
        | newer::TINTED_LEAVES
        | newer::FLASH
        | newer::SCULK_CHARGE => particle_options(e, ParticleOptions::Fixed(4)),
        newer::DUST | newer::EFFECT | newer::INSTANT_EFFECT => {
            particle_options(e, ParticleOptions::Fixed(8))
        }
        newer::DUST_COLOR_TRANSITION => particle_options(e, ParticleOptions::Fixed(12)),
        newer::SHRIEK => particle_options(e, ParticleOptions::VarInt),
        newer::VIBRATION => particle_options(e, ParticleOptions::Vibration),
        newer::TRAIL => particle_options(e, ParticleOptions::Trail),
        _ => Ok(()),
    }
}

fn removed_options(e: &mut Editor<'_, '_>, len: usize) -> Result<(), TranslateError> {
    let options = e.bytes(len)?;
    e.remove(&options)
}
