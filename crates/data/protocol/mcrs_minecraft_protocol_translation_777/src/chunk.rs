use alloc::vec::Vec;

use mcrs_minecraft_chunk::section::{Biomes, Blocks, NoiseBiomes};
use mcrs_minecraft_chunk::{DirectWidth, SectionKind, WireContainer, direct_bits, encode_cells};
use mcrs_minecraft_protocol::configuration::ClientboundRegistryData;
use mcrs_minecraft_protocol::{Decode, Encode, VarInt};
use mcrs_minecraft_random::QuartPos;
use mcrs_minecraft_random::zoom::{FiddleCache, cell_corners};
use mcrs_voxel::BlockPos;

use mcrs_minecraft_protocol_translation_core::Remap;
use mcrs_minecraft_protocol_translation_core::ids::{v777, v778};
use mcrs_minecraft_protocol_translation_core::{
    Dimensions, Editor, HopContext, Records, SessionState,
};
use mcrs_minecraft_protocol_translation_core::{Malformed, TranslateError};
use mcrs_minecraft_protocol_translation_rules::{
    SECTION_COUNTS_BYTES, map_block_states, map_section_updates,
};

const CELLS: usize = Blocks::ENTRY_COUNT;

const QUARTS: usize = NoiseBiomes::ENTRY_COUNT;

const BLOCK_STATE_EVENTS: [i32; 3] = [2001, 2014, 3008];

const LEVEL_EVENTS: [(i32, i32); 4] = [(1055, 1045), (1056, 1040), (1057, 1041), (1058, 1041)];

pub(crate) fn configure(
    dimensions: &mut Dimensions,
    id: i32,
    body: &[u8],
) -> Result<(), TranslateError> {
    if id != v778::configuration_clientbound::REGISTRY_DATA {
        return Ok(());
    }
    dimensions.read_dimension_types(body)?;
    let mut name = body;
    let registry = <&str>::decode(&mut name).map_err(|_| malformed())?;
    if registry == "minecraft:worldgen/biome" {
        let mut input = body;
        let data = ClientboundRegistryData::decode(&mut input).map_err(|_| malformed())?;
        dimensions.biome_count = Some(data.entries.len());
    }
    Ok(())
}

pub(crate) fn down(
    hop: &HopContext,
    session: &mut SessionState,
    id: i32,
    body: &[u8],
    out: &mut Records<'_>,
) -> Result<bool, TranslateError> {
    let states = hop.down.block_state;
    match id {
        v778::play_clientbound::LOGIN => {
            session.dimensions.enter_login(body)?;
            Ok(false)
        }
        v778::play_clientbound::RESPAWN => {
            session.dimensions.enter_respawn(body)?;
            Ok(false)
        }
        v778::play_clientbound::LEVEL_CHUNK_WITH_LIGHT => {
            let biomes = BiomeContext::of(session)?;
            out.edit(
                &mut session.edits,
                v777::play_clientbound::LEVEL_CHUNK_WITH_LIGHT,
                body,
                |e| level_chunk(e, &states, biomes),
            )?;
            Ok(true)
        }
        v778::play_clientbound::CHUNKS_BIOMES => {
            let biomes = BiomeContext::of(session)?;
            let height = session
                .dimensions
                .level_height
                .ok_or(TranslateError::Internal)?;
            let sections = usize::try_from(height >> 4).map_err(|_| TranslateError::Internal)?;
            out.edit(
                &mut session.edits,
                v777::play_clientbound::CHUNKS_BIOMES,
                body,
                |e| chunks_biomes(e, biomes, sections),
            )?;
            Ok(true)
        }
        v778::play_clientbound::BLOCK_UPDATE => {
            out.edit(
                &mut session.edits,
                v777::play_clientbound::BLOCK_UPDATE,
                body,
                |e| {
                    e.bytes(8)?;
                    e.map_var_int(&states).map(drop)
                },
            )?;
            Ok(true)
        }
        v778::play_clientbound::ADD_TRANSIENT_BLOCK => {
            out.edit(
                &mut session.edits,
                v777::play_clientbound::ADD_TRANSIENT_BLOCK,
                body,
                |e| {
                    e.bytes(8)?;
                    e.map_var_int(&states).map(drop)
                },
            )?;
            Ok(true)
        }
        v778::play_clientbound::SECTION_BLOCKS_UPDATE => {
            out.edit(
                &mut session.edits,
                v777::play_clientbound::SECTION_BLOCKS_UPDATE,
                body,
                |e| map_section_updates(e, &states),
            )?;
            Ok(true)
        }
        v778::play_clientbound::BLOCK_EVENT => {
            let blocks = hop.down.block;
            out.edit(
                &mut session.edits,
                v777::play_clientbound::BLOCK_EVENT,
                body,
                |e| {
                    e.bytes(10)?;
                    e.map_var_int(&blocks).map(drop)
                },
            )?;
            Ok(true)
        }
        v778::play_clientbound::LEVEL_EVENT => {
            out.edit(
                &mut session.edits,
                v777::play_clientbound::LEVEL_EVENT,
                body,
                |e| level_event(e, &states),
            )?;
            Ok(true)
        }
        _ => Ok(false),
    }
}

#[derive(Clone, Copy)]
struct BiomeContext {
    seed: Option<i64>,
    min_y: i32,
    biome_count: Option<usize>,
}

impl BiomeContext {
    fn of(session: &SessionState) -> Result<Self, TranslateError> {
        Ok(Self {
            seed: session.hashed_seed,
            min_y: session
                .dimensions
                .level_min_y
                .ok_or(TranslateError::Internal)?,
            biome_count: session.dimensions.biome_count,
        })
    }

    fn witness(self, x: i32, section_y: i32, z: i32, cache: &mut FiddleCache) -> Option<Witness> {
        let witness = self.seed.map(|seed| Witness {
            seed,
            corner: QuartPos::new(
                x.wrapping_mul(4),
                section_y.wrapping_mul(4),
                z.wrapping_mul(4),
            ),
        });
        if let Some(Witness { seed, corner }) = witness {
            let low = |value: i32| value.wrapping_sub(1);
            cache.begin(
                seed,
                [low(corner.x), low(corner.y), low(corner.z)],
                [6, 6, 6],
            );
        }
        witness
    }
}

#[derive(Clone, Copy)]
struct Witness {
    seed: i64,
    corner: QuartPos,
}

fn level_chunk(
    e: &mut Editor<'_, '_>,
    states: &Remap,
    biomes: BiomeContext,
) -> Result<(), TranslateError> {
    let x = *e.read::<i32>()?.value();
    let z = *e.read::<i32>()?.value();
    for _ in 0..*e.length()?.value() {
        e.read::<VarInt>()?;
        let longs = *e.length()?.value();
        e.bytes(longs.checked_mul(8).ok_or_else(malformed)?)?;
    }
    let data = e.read::<&[u8]>()?;
    let mut input = *data.value();
    let mut sections = Vec::with_capacity(input.len());
    let mut cache = FiddleCache::default();
    let mut section_y = biomes.min_y >> 4;
    while !input.is_empty() {
        let (counts, rest) = input
            .split_at_checked(SECTION_COUNTS_BYTES)
            .ok_or_else(malformed)?;
        sections.extend_from_slice(counts);
        input = rest;
        map_block_states(&mut input, &mut sections, states)?;
        let witness = biomes.witness(x, section_y, z, &mut cache);
        section_biomes(
            &mut input,
            &mut sections,
            witness,
            &mut cache,
            biomes.biome_count,
        )?;
        section_y = section_y.wrapping_add(1);
    }
    e.replace(&data, &sections.as_slice())
}

fn chunks_biomes(
    e: &mut Editor<'_, '_>,
    biomes: BiomeContext,
    sections: usize,
) -> Result<(), TranslateError> {
    let count = *e.length()?.value();
    let mut containers = Vec::new();
    let mut cache = FiddleCache::default();
    for _ in 0..count {
        let z = *e.read::<i32>()?.value();
        let x = *e.read::<i32>()?.value();
        let data = e.read::<&[u8]>()?;
        let mut input = *data.value();
        containers.clear();
        let mut section_y = biomes.min_y >> 4;
        for _ in 0..sections {
            let witness = biomes.witness(x, section_y, z, &mut cache);
            section_biomes(
                &mut input,
                &mut containers,
                witness,
                &mut cache,
                biomes.biome_count,
            )?;
            section_y = section_y.wrapping_add(1);
        }
        if !input.is_empty() {
            return Err(malformed());
        }
        e.replace(&data, &containers.as_slice())?;
    }
    Ok(())
}

fn section_biomes(
    input: &mut &[u8],
    out: &mut Vec<u8>,
    witness: Option<Witness>,
    cache: &mut FiddleCache,
    biome_count: Option<usize>,
) -> Result<(), TranslateError> {
    let container =
        WireContainer::read::<Biomes>(input, DirectWidth::Declared).map_err(|_| malformed())?;
    if let Some(id) = container.single() {
        out.push(0);
        return VarInt(i32::from(id))
            .encode(&mut *out)
            .map_err(|_| TranslateError::Internal);
    }
    let mut cells = [0u16; CELLS];
    container.unpack(&mut cells).map_err(|_| malformed())?;
    let mut quarts = [0u16; QUARTS];
    for (index, quart) in quarts.iter_mut().enumerate() {
        *quart = quart_biome(&cells, index, witness, cache)?;
    }
    encode_cells::<NoiseBiomes, QUARTS>(&quarts, biome_count.map_or(0, direct_bits), out).map_err(
        |_| {
            if biome_count.is_some() {
                TranslateError::Internal
            } else {
                TranslateError::InvalidState
            }
        },
    )
}

fn quart_biome(
    cells: &[u16; CELLS],
    index: usize,
    witness: Option<Witness>,
    cache: &mut FiddleCache,
) -> Result<u16, TranslateError> {
    let (i, j, k) = (index & 3, (index >> 4) & 3, (index >> 2) & 3);
    let cell = |x: usize, y: usize, z: usize| {
        cells
            .get(Blocks::index(4 * i + x, 4 * j + y, 4 * k + z))
            .copied()
            .ok_or(TranslateError::Internal)
    };
    let first = cell(0, 0, 0)?;
    let mut uniform = true;
    for y in 0..4 {
        for z in 0..4 {
            for x in 0..4 {
                uniform &= cell(x, y, z)? == first;
            }
        }
    }
    if uniform {
        return Ok(first);
    }
    if let Some(Witness { corner, .. }) = witness {
        let to_i32 = |value: usize| i32::try_from(value).map_err(|_| TranslateError::Internal);
        let quart = QuartPos::new(
            corner.x.wrapping_add(to_i32(i)?),
            corner.y.wrapping_add(to_i32(j)?),
            corner.z.wrapping_add(to_i32(k)?),
        );
        for y in 0..4 {
            for z in 0..4 {
                for x in 0..4 {
                    let pos = BlockPos::new(
                        quart.x.wrapping_mul(4).wrapping_add(to_i32(x)?),
                        quart.y.wrapping_mul(4).wrapping_add(to_i32(y)?),
                        quart.z.wrapping_mul(4).wrapping_add(to_i32(z)?),
                    );
                    let selected = cache
                        .cell_terms(pos)
                        .nearest(&cell_corners(pos, |corner| corner), pos);
                    if selected == quart {
                        return cell(x, y, z);
                    }
                }
            }
        }
    }
    cell(2, 2, 2)
}

fn level_event(e: &mut Editor<'_, '_>, states: &Remap) -> Result<(), TranslateError> {
    let event = e.read::<i32>()?;
    e.bytes(8)?;
    let data = e.read::<i32>()?;
    let source = *event.value();
    let target = LEVEL_EVENTS
        .iter()
        .find(|(from, _)| *from == source)
        .map_or(source, |(_, target)| *target);
    if target != source {
        e.replace(&event, &target)?;
    }
    if BLOCK_STATE_EVENTS.contains(&source) {
        let state = u32::try_from(*data.value()).map_err(|_| malformed())?;
        let mapped = i32::try_from(states.map(state)?).map_err(|_| TranslateError::Internal)?;
        if mapped != *data.value() {
            e.replace(&data, &mapped)?;
        }
    }
    Ok(())
}

fn malformed() -> TranslateError {
    TranslateError::Malformed(Malformed::Body)
}
