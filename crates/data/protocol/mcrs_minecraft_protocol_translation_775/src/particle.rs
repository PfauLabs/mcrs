use mcrs_minecraft_protocol_clientbound::packet_ids::v775::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{Editor, Edits, Records, TranslateError};
use mcrs_minecraft_protocol_translation_rules::Stacks;
use mcrs_minecraft_protocol_translation_rules::{
    map_level_particles, map_particle_with, particle_options,
};

use crate::stack;
use mcrs_minecraft_particle_key::particle_type_keys::{PARTICLE_TYPE_776, ParticleType};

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
    map_particle_with(stacks, e, options)
}

fn options(stacks: &mut Stacks<'_>, e: &mut Editor<'_, '_>, id: u32) -> Result<(), TranslateError> {
    match PARTICLE_TYPE_776.key(id) {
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
