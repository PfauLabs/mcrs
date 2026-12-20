use mcrs_minecraft_protocol_layout::{LEVEL_PARTICLES_HEAD_773, PARTICLES_773};
use mcrs_minecraft_protocol_translation_core::ids::v772::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{Editor, Edits, Records, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{
    map_level_particles, map_particle_with, particle_options,
};
use mcrs_minecraft_protocol_translation_stack::Stacks;

use crate::stack;
use mcrs_minecraft_protocol_translation_core::registry_ids::v773::particle_type as newer;

pub(crate) fn level_particles(
    stacks: &mut Stacks<'_>,
    edits: &mut Edits,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    map_level_particles(
        stacks,
        edits,
        target::LEVEL_PARTICLES,
        LEVEL_PARTICLES_HEAD_773,
        body,
        out,
        particle,
    )
}

pub(crate) fn particle(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    map_particle_with(stacks, e, options)
}

fn options(stacks: &mut Stacks<'_>, e: &mut Editor<'_, '_>, id: u32) -> Result<(), TranslateError> {
    match id {
        newer::DRAGON_BREATH | newer::FLASH | newer::EFFECT | newer::INSTANT_EFFECT => {
            let options =
                e.span(|e| particle_options(stacks, e, &PARTICLES_773, id, stack::down))?;
            e.remove(&options)?;
            stacks.count(1);
            Ok(())
        }
        _ => particle_options(stacks, e, &PARTICLES_773, id, stack::down),
    }
}
