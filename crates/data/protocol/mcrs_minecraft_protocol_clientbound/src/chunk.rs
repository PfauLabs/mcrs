use bitfield_struct::bitfield;
use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_chunk::section::{Biomes, Blocks};
use mcrs_minecraft_chunk::{
    ContainerError, PalettedContainer, SectionEntry, SectionKind, VoxelId, decode_container,
    direct_bits, encode_container,
};
use mcrs_minecraft_nbt::END_ID;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_protocol::{
    Decode as DecodeTrait, Encode as EncodeTrait, Error, ErrorKind, Result, VarInt, VarLong,
};
use mcrs_minecraft_wire::Sink;
use mcrs_minecraft_wire::{Decode, Encode};
use std::borrow::Cow;
use std::hash::Hash;

#[derive(Clone, PartialEq, Debug, Encode, Decode)]
pub struct ChunkData<'a> {
    pub heightmaps: Vec<(VarInt, Cow<'a, [u64]>)>,
    pub data: &'a [u8],
    pub block_entities: Cow<'a, [ChunkDataBlockEntity<'a>]>,
}

const BLOCKS_AND_BIOMES: [u8; 2000] = [0x80; 2000];

impl Default for ChunkData<'_> {
    fn default() -> Self {
        Self {
            heightmaps: vec![],
            data: BLOCKS_AND_BIOMES.as_slice(),
            block_entities: Cow::Borrowed(&[]),
        }
    }
}

#[derive(Clone, Copy)]
pub struct LightChunk(pub [u8; 2048]);

impl LightChunk {
    pub const ZERO: LightChunk = LightChunk([0u8; 2048]);

    pub const fn new(bytes: [u8; 2048]) -> Self {
        Self(bytes)
    }
}

impl Default for LightChunk {
    fn default() -> Self {
        LightChunk::ZERO
    }
}

impl PartialEq for LightChunk {
    fn eq(&self, other: &Self) -> bool {
        self.0[..] == other.0[..]
    }
}

impl Eq for LightChunk {}

impl std::fmt::Debug for LightChunk {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LightChunk")
            .field("len", &self.0.len())
            .finish()
    }
}

impl std::ops::Deref for LightChunk {
    type Target = [u8; 2048];
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl From<[u8; 2048]> for LightChunk {
    fn from(value: [u8; 2048]) -> Self {
        Self(value)
    }
}

impl EncodeTrait for LightChunk {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        VarInt(2048).encode(out)?;
        out.put(&self.0);
        Ok(())
    }
}

impl<'a> DecodeTrait<'a> for LightChunk {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        let len = VarInt::decode(r)?.0;
        if len != 2048 {
            return Err(ErrorKind::OutOfRange {
                what: "light section length",
                value: len,
            }
            .into());
        }
        let Some((bytes, rest)) = r.split_first_chunk::<2048>() else {
            return Err(ErrorKind::UnexpectedEnd.into());
        };
        *r = rest;
        Ok(LightChunk(*bytes))
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct LightData<'a> {
    pub sky_light_mask: Cow<'a, [u64]>,
    pub block_light_mask: Cow<'a, [u64]>,
    pub empty_sky_light_mask: Cow<'a, [u64]>,
    pub empty_block_light_mask: Cow<'a, [u64]>,
    pub sky_light_arrays: Cow<'a, [LightChunk]>,
    pub block_light_arrays: Cow<'a, [LightChunk]>,
}

impl LightData<'_> {
    #[must_use]
    pub fn heap_bytes(&self) -> usize {
        let Self {
            sky_light_mask,
            block_light_mask,
            empty_sky_light_mask,
            empty_block_light_mask,
            sky_light_arrays,
            block_light_arrays,
        } = self;
        [
            size_of_val(&**sky_light_mask),
            size_of_val(&**block_light_mask),
            size_of_val(&**empty_sky_light_mask),
            size_of_val(&**empty_block_light_mask),
            size_of_val(&**sky_light_arrays),
            size_of_val(&**block_light_arrays),
        ]
        .into_iter()
        .fold(0, usize::saturating_add)
    }
}

fn encode_bit_set(words: &[u64], out: &mut impl Sink) -> Result<()> {
    let used = words
        .iter()
        .enumerate()
        .rev()
        .find(|&(_, &word)| word != 0)
        .map_or(0, |(index, &word)| {
            index * 8 + (8 - word.leading_zeros() as usize / 8)
        });
    VarInt(used as i32).encode(out)?;
    let mut left = used;
    for word in words {
        let take = left.min(8);
        if let Some(bytes) = word.to_le_bytes().get(..take) {
            out.put(bytes);
        }
        left -= take;
    }
    Ok(())
}

fn decode_bit_set<'a>(r: &mut &'a [u8]) -> Result<Cow<'a, [u64]>> {
    let bytes = <&[u8]>::decode(r)?;
    Ok(Cow::Owned(
        bytes
            .chunks(8)
            .map(|chunk| {
                let mut word = [0u8; 8];
                for (byte, read) in word.iter_mut().zip(chunk) {
                    *byte = *read;
                }
                u64::from_le_bytes(word)
            })
            .collect(),
    ))
}

impl EncodeTrait for LightData<'_> {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        encode_bit_set(&self.sky_light_mask, out)?;
        encode_bit_set(&self.block_light_mask, out)?;
        encode_bit_set(&self.empty_sky_light_mask, out)?;
        encode_bit_set(&self.empty_block_light_mask, out)?;
        self.sky_light_arrays.encode(out)?;
        self.block_light_arrays.encode(out)
    }
}

impl<'a> DecodeTrait<'a> for LightData<'a> {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        Ok(Self {
            sky_light_mask: decode_bit_set(r)?,
            block_light_mask: decode_bit_set(r)?,
            empty_sky_light_mask: decode_bit_set(r)?,
            empty_block_light_mask: decode_bit_set(r)?,
            sky_light_arrays: DecodeTrait::decode(r)?,
            block_light_arrays: DecodeTrait::decode(r)?,
        })
    }
}

impl Default for LightData<'_> {
    fn default() -> Self {
        Self {
            sky_light_mask: Cow::Borrowed(&[]),
            block_light_mask: Cow::Borrowed(&[]),
            empty_sky_light_mask: Cow::Borrowed(&[]),
            empty_block_light_mask: Cow::Borrowed(&[]),
            sky_light_arrays: Cow::Borrowed(&[]),
            block_light_arrays: Cow::Borrowed(&[]),
        }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct ChunkDataBlockEntity<'a> {
    pub packed_xz: i8,
    pub y: i16,
    pub kind: BlockEntityType,
    pub data: Cow<'a, NbtCompound>,
}

impl EncodeTrait for ChunkDataBlockEntity<'_> {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        self.packed_xz.encode(out)?;
        self.y.encode(out)?;
        self.kind.encode(out)?;
        if self.data.is_empty() {
            END_ID.encode(out)
        } else {
            self.data.encode(out)
        }
    }
}

impl<'a> DecodeTrait<'a> for ChunkDataBlockEntity<'a> {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        let packed_xz = i8::decode(r)?;
        let y = i16::decode(r)?;
        let kind = BlockEntityType::decode(r)?;
        let data = match r.split_first() {
            Some((&END_ID, rest)) => {
                *r = rest;
                NbtCompound::new()
            }
            _ => NbtCompound::decode(r)?,
        };
        Ok(Self {
            packed_xz,
            y,
            kind,
            data: Cow::Owned(data),
        })
    }
}

#[bitfield(u64)]
#[derive(PartialEq, Eq)]
pub struct ChunkBlockUpdateEntry {
    #[bits(4)]
    pub off_y: u8,
    #[bits(4)]
    pub off_z: u8,
    #[bits(4)]
    pub off_x: u8,
    pub block_state: u16,
    #[bits(36)]
    _pad: u64,
}

impl mcrs_minecraft_protocol::Encode for ChunkBlockUpdateEntry {
    fn encode(&self, out: &mut impl Sink) -> Result<()> {
        VarLong(self.0 as _).encode(out)
    }
}

impl mcrs_minecraft_protocol::Decode<'_> for ChunkBlockUpdateEntry {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(ChunkBlockUpdateEntry(VarLong::decode(r)?.0 as _))
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct ChunkSection {
    pub blocks: PalettedContainer<VoxelId, { Blocks::SIZE }>,
    pub biomes: PalettedContainer<u8, { Biomes::SIZE }>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CellKind {
    Air,
    Block,
    WithFluid,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SectionDirectBits {
    pub blocks: u32,
    pub biomes: u32,
}

impl SectionDirectBits {
    pub fn of_block_states_and_biomes(block_state_count: usize, biome_registry_len: usize) -> Self {
        Self {
            blocks: direct_bits(block_state_count),
            biomes: direct_bits(biome_registry_len),
        }
    }
}

pub fn encode_section<B: SectionEntry<Section = Blocks> + Hash + Eq>(
    blocks: &PalettedContainer<B, { Blocks::SIZE }>,
    biomes: &PalettedContainer<u8, { Biomes::SIZE }>,
    direct_bits: SectionDirectBits,
    kind_of: impl Fn(B) -> CellKind,
    out: &mut impl Sink,
) -> Result<(), ContainerError> {
    let mut not_air = 0u16;
    let mut fluid = 0u16;
    let mut tally = |state, cells: u16| match kind_of(state) {
        CellKind::Air => {}
        CellKind::Block => not_air += cells,
        CellKind::WithFluid => {
            not_air += cells;
            fluid += cells;
        }
    };
    blocks.for_each_counted(&mut tally);
    for count in [not_air, fluid] {
        out.put(&count.to_be_bytes());
    }
    encode_container(blocks, direct_bits.blocks, out)?;
    encode_container(biomes, direct_bits.biomes, out)
}

impl ChunkSection {
    fn read(r: &mut &[u8], direct_bits: SectionDirectBits) -> Result<Self> {
        let [_not_air, _fluid] = <[u16; 2]>::decode(r)?;
        Ok(Self {
            blocks: decode_container(r, direct_bits.blocks)?,
            biomes: decode_container(r, direct_bits.biomes)?,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, thiserror::Error)]
pub enum SectionsError {
    #[error("chunk section {index}: {error}")]
    Blocks { index: usize, error: Error },
    #[error("biomes of chunk section {index}: {error}")]
    Biomes { index: usize, error: Error },
    #[error("{0} bytes follow the chunk sections")]
    TrailingBytes(usize),
}

#[derive(Clone, Copy, PartialEq, Debug, Encode, Decode)]
pub struct ColumnBiomesData<'a> {
    pub z: i32,
    pub x: i32,
    pub data: &'a [u8],
}

impl ColumnBiomesData<'_> {
    pub fn sections(
        &self,
        section_count: usize,
        biome_registry_len: usize,
    ) -> std::result::Result<Vec<PalettedContainer<u8, { Biomes::SIZE }>>, SectionsError> {
        let direct_bits = direct_bits(biome_registry_len);
        let mut r = self.data;
        let sections = (0..section_count)
            .map(|index| {
                decode_container(&mut r, direct_bits).map_err(|error| SectionsError::Biomes {
                    index,
                    error: error.into(),
                })
            })
            .collect::<std::result::Result<Vec<_>, _>>()?;
        if !r.is_empty() {
            return Err(SectionsError::TrailingBytes(r.len()));
        }
        Ok(sections)
    }
}

impl ChunkData<'_> {
    pub fn sections(
        &self,
        section_count: usize,
        block_state_count: usize,
        biome_registry_len: usize,
    ) -> std::result::Result<Vec<ChunkSection>, SectionsError> {
        let direct_bits =
            SectionDirectBits::of_block_states_and_biomes(block_state_count, biome_registry_len);
        let mut r = self.data;
        let sections = (0..section_count)
            .map(|index| {
                ChunkSection::read(&mut r, direct_bits)
                    .map_err(|error| SectionsError::Blocks { index, error })
            })
            .collect::<std::result::Result<Vec<_>, _>>()?;
        if !r.is_empty() {
            return Err(SectionsError::TrailingBytes(r.len()));
        }
        Ok(sections)
    }
}
