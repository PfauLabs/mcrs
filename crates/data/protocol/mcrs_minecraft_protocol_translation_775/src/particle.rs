use mcrs_minecraft_protocol_translation_core::{Editor, TranslateError};
use mcrs_minecraft_protocol_translation_rules::Stacks;
use mcrs_minecraft_protocol_translation_rules::{map_particle_with, particle_options};

use crate::stack;
use mcrs_minecraft_particle_key::particle_type_keys::ParticleType;

pub(crate) fn particle(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    map_particle_with(stacks, e, options)
}

fn options(stacks: &mut Stacks<'_>, e: &mut Editor<'_, '_>, id: u32) -> Result<(), TranslateError> {
    let newer = stacks
        .remaps()
        .from
        .particle_types
        .ok_or(TranslateError::Internal)?;
    match newer.key(id) {
        Some(
            ParticleType::Geyser
            | ParticleType::GeyserPlume
            | ParticleType::GeyserBase
            | ParticleType::GeyserPoof,
        ) => {
            let options = e.span(|e| particle_options(stacks, e, id, stack::down))?;
            e.remove(&options)
        }
        _ => particle_options(stacks, e, id, stack::down),
    }
}
