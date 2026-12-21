use alloc::vec::Vec;
use core::mem;
use mcrs_minecraft_protocol::Decode;
use mcrs_minecraft_protocol::RawBytes;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_translation_rules::Handled;

use mcrs_minecraft_protocol_clientbound::packet_ids::v776::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{
    Editor, Edits, HopContext, MALFORMED, Records, SessionState, TranslateError,
};
use mcrs_minecraft_random::Random;
use mcrs_minecraft_random::legacy::LegacyRandom;

use crate::body::POPLAR_LEAVES;
use crate::stack;
use mcrs_minecraft_particle_key::particle_type_keys::ParticleType;
use mcrs_minecraft_protocol_translation_rules::Stacks;
use mcrs_minecraft_protocol_translation_rules::{OptionsLoss, map_particle};

const BURST_LIMIT: usize = 64;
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
    let (Some(older), Some(newer)) = (down.to.particle_types, down.from.particle_types) else {
        return Err(TranslateError::Internal);
    };
    let mut peek = e.rest();
    let id = u32::try_from(VarInt::decode(&mut peek)?.0).map_err(|_| MALFORMED)?;
    let key = newer.key(id);
    let Some(leaves) = POPLAR_LEAVES
        .iter()
        .find(|leaves| key == Some(leaves.particle))
    else {
        return map_particle(stacks, e, stack::down, OptionsLoss::Counted);
    };
    let tinted = older
        .id(ParticleType::TintedLeaves)
        .and_then(|id| i32::try_from(id).ok())
        .ok_or(TranslateError::Internal)?;
    let read = e.read::<VarInt>()?;
    e.replace(&read, &VarInt(tinted))?;
    e.insert(&read, &RawBytes(&leaves.color.to_be_bytes()))
}
