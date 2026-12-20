use alloc::vec::Vec;
use core::mem;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::RawBytes;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_rules::Handled;

use mcrs_minecraft_protocol_translation_core::ids::v776::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{
    Editor, Edits, HopContext, MALFORMED, Records, SessionState, TranslateError,
};
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::legacy::LegacyRandom;

use crate::stack;
use mcrs_minecraft_particle::PARTICLES_777;
use mcrs_minecraft_protocol_translation_core::registry_ids::v776::particle_type as older;
use mcrs_minecraft_protocol_translation_core::registry_ids::v777::particle_type as newer;
use mcrs_minecraft_protocol_translation_rules::Stacks;
use mcrs_minecraft_protocol_translation_rules::particle_options;

pub(crate) use older::WAX_ON;

const BURST_LIMIT: usize = 64;
const MODE_RANDOM_SPEED: i32 = 2;
const MODE_UNIFORM_SPEED: i32 = 1;

pub(crate) struct PoplarLeaves {
    pub key: &'static str,
    pub id: u32,
    pub color: u32,
}

pub(crate) const POPLAR_LEAVES: [PoplarLeaves; 3] = [
    PoplarLeaves {
        key: "minecraft:red_poplar_leaves",
        id: newer::RED_POPLAR_LEAVES,
        color: 0xFFFF_483A,
    },
    PoplarLeaves {
        key: "minecraft:orange_poplar_leaves",
        id: newer::ORANGE_POPLAR_LEAVES,
        color: 0xFFFF_761B,
    },
    PoplarLeaves {
        key: "minecraft:yellow_poplar_leaves",
        id: newer::YELLOW_POPLAR_LEAVES,
        color: 0xFFFF_A62E,
    },
];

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
) -> Result<Handled, TranslateError> {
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
    Ok(Handled::Done)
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
        particle(stacks, e)?;
        let tail = e.read_to(&[])?;
        e.remove(&tail)?;
        Ok(tail.bytes())
    })?;
    let [limiter, always] = <[u8; 2]>::decode(&mut input).map_err(|_| MALFORMED)?;
    let at = [
        f64::decode(&mut input).map_err(|_| MALFORMED)?,
        f64::decode(&mut input).map_err(|_| MALFORMED)?,
        f64::decode(&mut input).map_err(|_| MALFORMED)?,
    ];
    let spread = [
        f32::decode(&mut input).map_err(|_| MALFORMED)?,
        f32::decode(&mut input).map_err(|_| MALFORMED)?,
        f32::decode(&mut input).map_err(|_| MALFORMED)?,
    ];
    let speeds = [
        f32::decode(&mut input).map_err(|_| MALFORMED)?,
        f32::decode(&mut input).map_err(|_| MALFORMED)?,
        f32::decode(&mut input).map_err(|_| MALFORMED)?,
    ];
    let count = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
    let mode = VarInt::decode(&mut input).map_err(|_| MALFORMED)?.0;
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

pub(crate) fn particle(
    stacks: &mut Stacks<'_>,
    e: &mut Editor<'_, '_>,
) -> Result<(), TranslateError> {
    let down = stacks.remaps();
    let read = e.read::<VarInt>()?;
    let id = u32::try_from(read.value().0).map_err(|_| MALFORMED)?;
    let Some(leaves) = POPLAR_LEAVES.iter().find(|leaves| leaves.id == id) else {
        e.replace(&read, &VarInt(down.particle_type.wire(id)?))?;
        return particle_options(stacks, e, &PARTICLES_777, id, stack::down);
    };
    let tinted = i32::try_from(older::TINTED_LEAVES).map_err(|_| TranslateError::Internal)?;
    e.replace(&read, &VarInt(tinted))?;
    e.insert(&read, &RawBytes(&leaves.color.to_be_bytes()))
}
