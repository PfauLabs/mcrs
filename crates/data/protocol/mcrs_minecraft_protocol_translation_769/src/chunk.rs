use alloc::vec::Vec;

use mcrs_minecraft_chunk::section::{Blocks, NoiseBiomes, SectionKind};
use mcrs_minecraft_chunk::{DirectWidth, WireContainer};
use mcrs_minecraft_protocol::nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_minecraft_protocol::{Decode, VarInt};
use mcrs_minecraft_protocol_clientbound::packet_ids::v769::play_clientbound as target;
use mcrs_minecraft_protocol_translation_core::{
    Editor, Frame, MALFORMED, Remap, SessionState, TranslateError,
};
use mcrs_minecraft_protocol_translation_rules::{Ctx, Handled, block_entities, block_entity_types};

use crate::spawner;
use crate::state::State;

const POSITION_BYTES: usize = 2 * size_of::<i32>();
const BLOCK_COUNT_BYTES: usize = size_of::<i16>();
const BLOCK_INDIRECT_BITS: u8 = 8;
const BIOME_INDIRECT_BITS: u8 = 3;
const HEIGHTMAPS: [(i32, &str); 2] = [(1, "WORLD_SURFACE"), (4, "MOTION_BLOCKING")];

pub(crate) fn level_chunk(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let types = block_entity_types(c.hop)?;
    let states = c.hop.down.block_state;
    let sections = sections(c.session)?;
    let mut scratch = core::mem::take(&mut c.session.scratch);
    let degraded = &mut c.session.counters.degraded;
    let edited = c.out.edit(
        &mut c.session.edits,
        target::LEVEL_CHUNK_WITH_LIGHT,
        frame.body,
        |e| {
            e.bytes(POSITION_BYTES)?;
            heightmaps(e)?;
            section_data(e, &mut scratch, |input, out| {
                for _ in 0..sections {
                    let (count, rest) =
                        input.split_at_checked(BLOCK_COUNT_BYTES).ok_or(MALFORMED)?;
                    *input = rest;
                    out.extend_from_slice(count);
                    block_states(input, out, &states)?;
                    biomes(input, out)?;
                }
                Ok(())
            })?;
            block_entities(e, &types, spawner::saved, |_, _| Ok(0), degraded)
        },
    );
    c.session.scratch = scratch;
    edited?;
    Ok(Handled::Done)
}

pub(crate) fn chunks_biomes(
    c: &mut Ctx<'_, State>,
    frame: Frame<'_>,
) -> Result<Handled, TranslateError> {
    let sections = sections(c.session)?;
    let mut scratch = core::mem::take(&mut c.session.scratch);
    let edited = c.out.edit(
        &mut c.session.edits,
        target::CHUNKS_BIOMES,
        frame.body,
        |e| {
            for _ in 0..*e.length()?.value() {
                e.bytes(POSITION_BYTES)?;
                section_data(e, &mut scratch, |input, out| {
                    for _ in 0..sections {
                        biomes(input, out)?;
                    }
                    Ok(())
                })?;
            }
            Ok(())
        },
    );
    c.session.scratch = scratch;
    edited?;
    Ok(Handled::Done)
}

fn sections(session: &SessionState) -> Result<usize, TranslateError> {
    let height = session
        .dimensions
        .level_height
        .ok_or(TranslateError::Internal)?;
    usize::try_from(height >> 4).map_err(|_| TranslateError::Internal)
}

fn heightmaps(e: &mut Editor<'_, '_>) -> Result<(), TranslateError> {
    let maps = e.span(|e| {
        let mut maps = NbtCompound::new();
        for _ in 0..*e.length()?.value() {
            let kind = e.read::<VarInt>()?;
            let kind = kind.value().0;
            let count = *e.length()?.value();
            let longs = e.bytes(count.checked_mul(size_of::<i64>()).ok_or(MALFORMED)?)?;
            if let Some((_, name)) = HEIGHTMAPS.iter().find(|(id, _)| *id == kind) {
                let (longs, _) = longs.value().as_chunks();
                let longs: Vec<i64> = longs.iter().map(|long| i64::from_be_bytes(*long)).collect();
                maps.put(name, NbtTag::LongArray(longs));
            }
        }
        Ok(maps)
    })?;
    e.replace(&maps, maps.value())
}

fn section_data<'a>(
    e: &mut Editor<'a, '_>,
    scratch: &mut Vec<u8>,
    write: impl FnOnce(&mut &[u8], &mut Vec<u8>) -> Result<(), TranslateError>,
) -> Result<(), TranslateError> {
    let data = e.span(|e| {
        let len = *e.length()?.value();
        e.bytes(len).map(|data| *data.value())
    })?;
    scratch.clear();
    let mut input: &[u8] = data.value();
    write(&mut input, scratch)?;
    let len = i32::try_from(scratch.len()).map_err(|_| MALFORMED)?;
    e.replace(
        &data,
        &(VarInt(len), mcrs_minecraft_protocol::RawBytes(scratch)),
    )
}

fn block_states(
    input: &mut &[u8],
    out: &mut Vec<u8>,
    states: &Remap,
) -> Result<(), TranslateError> {
    let start = out.len();
    WireContainer::read::<Blocks>(input, DirectWidth::Declared)
        .map_err(|_| MALFORMED)?
        .write_mapped(&mut *out, |id| states.map_cell(id))
        .map_err(|_| MALFORMED)?;
    count_longs(out, start, BLOCK_INDIRECT_BITS)
}

fn biomes(input: &mut &[u8], out: &mut Vec<u8>) -> Result<(), TranslateError> {
    let start = out.len();
    container::<NoiseBiomes>(input, out)?;
    count_longs(out, start, BIOME_INDIRECT_BITS)
}

fn container<K: SectionKind>(input: &mut &[u8], out: &mut Vec<u8>) -> Result<(), TranslateError> {
    let start = *input;
    WireContainer::read::<K>(input, DirectWidth::Declared).map_err(|_| MALFORMED)?;
    let read = start.len().saturating_sub(input.len());
    out.extend_from_slice(start.get(..read).ok_or(TranslateError::Internal)?);
    Ok(())
}

fn count_longs(out: &mut Vec<u8>, start: usize, indirect_bits: u8) -> Result<(), TranslateError> {
    let written = out.get(start..).ok_or(TranslateError::Internal)?;
    let mut rest = written;
    let bits = u8::decode(&mut rest).map_err(|_| MALFORMED)?;
    let ids = match bits {
        0 => 1,
        _ if bits <= indirect_bits => VarInt::decode(&mut rest).map_err(|_| MALFORMED)?.0,
        _ => 0,
    };
    for _ in 0..ids {
        VarInt::decode(&mut rest).map_err(|_| MALFORMED)?;
    }
    let header = written.len().saturating_sub(rest.len());
    let longs = i32::try_from(rest.len() / size_of::<i64>()).map_err(|_| MALFORMED)?;
    let end = out.len();
    mcrs_minecraft_protocol::Encode::encode(&VarInt(longs), &mut *out)
        .map_err(|_| TranslateError::Internal)?;
    let count = out.len() - end;
    let at = start + header;
    out.get_mut(at..)
        .ok_or(TranslateError::Internal)?
        .rotate_right(count);
    Ok(())
}
