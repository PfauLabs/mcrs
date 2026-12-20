use mcrs_minecraft_particle::PARTICLES_776;
use mcrs_minecraft_protocol_layout::LEVEL_PARTICLES_HEAD_776;
use mcrs_minecraft_protocol_translation_core::ids::v775::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{Editor, Edits, Records, TranslateError};
use mcrs_minecraft_protocol_translation_rules::Stacks;
use mcrs_minecraft_protocol_translation_rules::{
    map_level_particles, map_particle_with, particle_options,
};

use crate::stack;
use mcrs_minecraft_protocol_translation_core::registry_ids::v776::particle_type as newer;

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
        LEVEL_PARTICLES_HEAD_776,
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
        newer::GEYSER | newer::GEYSER_PLUME | newer::GEYSER_BASE | newer::GEYSER_POOF => {
            let options =
                e.span(|e| particle_options(stacks, e, &PARTICLES_776, id, stack::down))?;
            e.remove(&options)
        }
        _ => particle_options(stacks, e, &PARTICLES_776, id, stack::down),
    }
}
