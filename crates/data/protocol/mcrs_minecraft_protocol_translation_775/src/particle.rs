use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_776::stack::Stacks;
use mcrs_minecraft_protocol_translation_776::{ParticleOptions, particle_options};
use mcrs_minecraft_protocol_translation_core::ids::v775::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{Cursor, MALFORMED, Records, TranslateError};

use crate::registry_ids::v776::particle_type as newer;
use crate::stack;

const LEVEL_PARTICLES_HEAD: usize = 46;

pub(crate) fn level_particles(
    stacks: &mut Stacks<'_>,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<(), TranslateError> {
    out.rewrite(target::LEVEL_PARTICLES, body, |c| {
        c.bytes(LEVEL_PARTICLES_HEAD)?;
        particle(stacks, c)?;
        if !c.rest().is_empty() {
            return Err(MALFORMED);
        }
        Ok(())
    })
}

pub(crate) fn particle(
    stacks: &mut Stacks<'_>,
    c: &mut Cursor<'_, '_>,
) -> Result<(), TranslateError> {
    let down = stacks.remaps();
    let at = c.at();
    let id = u32::try_from(c.var_int()?).map_err(|_| MALFORMED)?;
    c.cut(at)?;
    c.put_encoded(&VarInt(down.particle_type.wire(id)?))?;
    match id {
        newer::GEYSER | newer::GEYSER_PLUME => removed_options(c, 4),
        newer::GEYSER_BASE | newer::GEYSER_POOF => removed_options(c, 8),
        newer::BLOCK
        | newer::BLOCK_MARKER
        | newer::FALLING_DUST
        | newer::DUST_PILLAR
        | newer::BLOCK_CRUMBLE => c.map_var_int(&down.block_state).map(drop),
        newer::ITEM => stack::down(stacks, c),
        newer::DRAGON_BREATH
        | newer::ENTITY_EFFECT
        | newer::TINTED_LEAVES
        | newer::FLASH
        | newer::SCULK_CHARGE => particle_options(c, ParticleOptions::Fixed(4)),
        newer::DUST | newer::EFFECT | newer::INSTANT_EFFECT => {
            particle_options(c, ParticleOptions::Fixed(8))
        }
        newer::DUST_COLOR_TRANSITION => particle_options(c, ParticleOptions::Fixed(12)),
        newer::SHRIEK => particle_options(c, ParticleOptions::VarInt),
        newer::VIBRATION => particle_options(c, ParticleOptions::Vibration),
        newer::TRAIL => particle_options(c, ParticleOptions::Trail),
        _ => Ok(()),
    }
}

fn removed_options(c: &mut Cursor<'_, '_>, len: usize) -> Result<(), TranslateError> {
    let at = c.at();
    c.bytes(len)?;
    c.cut(at)
}
