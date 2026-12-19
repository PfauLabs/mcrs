use alloc::vec::Vec;
use core::mem;
use mcrs_minecraft_protocol::RawBytes;
use mcrs_minecraft_protocol::VarInt;

use mcrs_minecraft_protocol_translation_core::ids::v776::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{
    Cursor, Editor, Edits, HopContext, MALFORMED, Records, SessionState, TranslateError,
    read_array, read_var_int,
};
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::legacy::LegacyRandom;

use crate::registry_ids::v776::particle_type as older;
use crate::registry_ids::v777::particle_type as newer;
use crate::stack::Stacks;
use crate::stack_edit;

pub(crate) use older::WAX_ON;

const BURST_LIMIT: usize = 64;
const RED_POPLAR: u32 = 0xFFFF_483A;
const ORANGE_POPLAR: u32 = 0xFFFF_761B;
const YELLOW_POPLAR: u32 = 0xFFFF_A62E;
const MODE_RANDOM_SPEED: i32 = 2;
const MODE_UNIFORM_SPEED: i32 = 1;

pub(crate) struct Burst {
    pub particle: u32,
    pub at: [f64; 3],
    pub spread: [f32; 3],
    pub speed: f32,
    pub count: i32,
}

pub(crate) fn burst(
    out: &mut Records<'_>,
    edits: &mut Edits,
    burst: Burst,
) -> Result<(), TranslateError> {
    let particle = i32::try_from(burst.particle).map_err(|_| TranslateError::Internal)?;
    out.edit(edits, target::LEVEL_PARTICLES, &[], |e| {
        let here = e.here();
        let flags = [0u8; 2];
        let tail = (burst.speed, burst.count, VarInt(particle));
        e.insert(&here, &(flags, burst.at, burst.spread, tail))
    })
}

pub(crate) fn level_particles(
    hop: &HopContext,
    session: &mut SessionState,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let mut scratch = mem::take(&mut session.scratch);
    scratch.clear();
    let start = out.buf.len();
    let mut excess = 0usize;
    let mut degraded = 0u64;
    let mut stacks = Stacks::new(&hop.down, &[], &mut degraded);
    let edits = &mut session.edits;
    let result = burst_packets(&mut stacks, body, &mut scratch, edits, out, &mut excess);
    session.scratch = scratch;
    if let Err(error) = result {
        out.buf.truncate(start);
        return Err(error);
    }
    session.count_degraded(degraded.saturating_add(u64::from(excess > 0)));
    Ok(true)
}

fn burst_packets(
    stacks: &mut Stacks<'_>,
    body: &[u8],
    particle_bytes: &mut Vec<u8>,
    edits: &mut Edits,
    out: &mut Records<'_>,
    excess: &mut usize,
) -> Result<(), TranslateError> {
    let mut input = edits.apply(body, particle_bytes, |e| {
        edit_particle(stacks, e)?;
        let tail = e.read_to(&[])?;
        e.remove(&tail)?;
        Ok(tail.bytes())
    })?;
    let [limiter, always] = read_array(&mut input)?;
    let at = [
        f64::from_be_bytes(read_array(&mut input)?),
        f64::from_be_bytes(read_array(&mut input)?),
        f64::from_be_bytes(read_array(&mut input)?),
    ];
    let spread = [
        f32::from_be_bytes(read_array(&mut input)?),
        f32::from_be_bytes(read_array(&mut input)?),
        f32::from_be_bytes(read_array(&mut input)?),
    ];
    let speeds = [
        f32::from_be_bytes(read_array(&mut input)?),
        f32::from_be_bytes(read_array(&mut input)?),
        f32::from_be_bytes(read_array(&mut input)?),
    ];
    let count = read_var_int(&mut input)?;
    let mode = read_var_int(&mut input)?;
    if !input.is_empty() {
        return Err(MALFORMED);
    }
    let particle_bytes = particle_bytes.as_slice();
    let mut packet = |out: &mut Records<'_>,
                      at: [f64; 3],
                      spread: [f32; 3],
                      speed: f32,
                      count: i32|
     -> Result<(), TranslateError> {
        out.edit(edits, target::LEVEL_PARTICLES, &[], |e| {
            let here = e.here();
            let tail = (speed, count, RawBytes(particle_bytes));
            e.insert(&here, &([limiter, always], at, spread, tail))
        })
    };
    if count <= 0 {
        let velocity = [
            speeds[0] * spread[0],
            speeds[1] * spread[1],
            speeds[2] * spread[2],
        ];
        return packet(out, at, velocity, 1.0, 0);
    }
    if mode != MODE_UNIFORM_SPEED && mode != MODE_RANDOM_SPEED {
        let speed = speeds[0].max(speeds[1]).max(speeds[2]);
        return packet(out, at, spread, speed, count);
    }
    let total = usize::try_from(count).map_err(|_| MALFORMED)?;
    let emitted = total.min(BURST_LIMIT);
    *excess = total - emitted;
    let seed = at[0].to_bits()
        ^ at[1].to_bits().rotate_left(21)
        ^ at[2].to_bits().rotate_left(42)
        ^ u64::from(count.unsigned_abs());
    let mut random = LegacyRandom::new(seed);
    for _ in 0..emitted {
        let mut place = at;
        for (axis, reach) in place.iter_mut().zip(spread) {
            *axis += f64::from(random.next_f32() * reach);
        }
        let mut velocity = speeds;
        if mode == MODE_RANDOM_SPEED {
            for axis in &mut velocity {
                *axis *= random.next_f32();
            }
        }
        packet(out, place, velocity, 1.0, 0)?;
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParticleOptions {
    Fixed(usize),
    VarInt,
    Vibration,
    Trail,
}

pub fn particle_options(
    c: &mut Cursor<'_, '_>,
    options: ParticleOptions,
) -> Result<(), TranslateError> {
    match options {
        ParticleOptions::Fixed(len) => c.bytes(len).map(drop),
        ParticleOptions::VarInt => c.var_int().map(drop),
        ParticleOptions::Vibration => {
            match c.var_int()? {
                0 => {
                    c.bytes(8)?;
                }
                1 => {
                    c.var_int()?;
                    c.bytes(4)?;
                }
                _ => return Err(MALFORMED),
            }
            c.var_int().map(drop)
        }
        ParticleOptions::Trail => {
            c.bytes(28)?;
            c.var_int().map(drop)
        }
    }
}

pub(crate) fn edit_particle(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let down = stacks.remaps();
    let read = e.read::<VarInt>()?;
    let id = u32::try_from(read.value().0).map_err(|_| MALFORMED)?;
    let colour = match id {
        newer::RED_POPLAR_LEAVES => RED_POPLAR,
        newer::ORANGE_POPLAR_LEAVES => ORANGE_POPLAR,
        newer::YELLOW_POPLAR_LEAVES => YELLOW_POPLAR,
        _ => {
            e.replace(&read, &VarInt(down.particle_type.wire(id)?))?;
            return edit_options(stacks, id, e);
        }
    };
    let tinted = i32::try_from(older::TINTED_LEAVES).map_err(|_| TranslateError::Internal)?;
    e.replace(&read, &VarInt(tinted))?;
    e.insert(&read, &RawBytes(&colour.to_be_bytes()))
}

fn edit_options(
    stacks: &mut Stacks<'_>,
    id: u32,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let down = stacks.remaps();
    match id {
        newer::BLOCK
        | newer::BLOCK_MARKER
        | newer::FALLING_DUST
        | newer::DUST_PILLAR
        | newer::BLOCK_CRUMBLE => e.map_var_int(&down.block_state).map(drop),
        newer::ITEM => stack_edit::down(stacks, e),
        newer::GEYSER
        | newer::GEYSER_PLUME
        | newer::DRAGON_BREATH
        | newer::ENTITY_EFFECT
        | newer::TINTED_LEAVES
        | newer::FLASH
        | newer::SCULK_CHARGE => e.bytes(4).map(drop),
        newer::GEYSER_BASE
        | newer::GEYSER_POOF
        | newer::DUST
        | newer::EFFECT
        | newer::INSTANT_EFFECT => e.bytes(8).map(drop),
        newer::DUST_COLOR_TRANSITION => e.bytes(12).map(drop),
        newer::SHRIEK => e.read::<VarInt>().map(drop),
        newer::VIBRATION => {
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
        newer::TRAIL => {
            e.bytes(28)?;
            e.read::<VarInt>().map(drop)
        }
        _ => Ok(()),
    }
}
