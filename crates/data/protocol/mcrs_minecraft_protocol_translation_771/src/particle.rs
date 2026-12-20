use mcrs_minecraft_protocol_clientbound::packet_ids::v771::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{Editor, Edits, Records, TranslateError};
use mcrs_minecraft_protocol_translation_rules::Stacks;
use mcrs_minecraft_protocol_translation_rules::{
    map_level_particles, map_particle_with, particle_options,
};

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
    map_particle_with(stacks, e, |stacks, e, id| {
        particle_options(stacks, e, id, stack::down)
    })
}
