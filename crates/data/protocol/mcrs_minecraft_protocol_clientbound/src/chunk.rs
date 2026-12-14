use crate::section::{NetworkSectionKind, PaletteForm, SectionEntry, SectionValue, direct_bits};
use bitfield_struct::bitfield;
use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_chunk::section::{Biomes, Blocks};
use mcrs_minecraft_chunk::{
    Bits, DataLength, PackedArray, PalettedContainer, RemapError, SectionKind, VoxelId,
};
use mcrs_minecraft_nbt::END_ID;
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;
use mcrs_minecraft_protocol::wire::{Context, bail, ensure};
use mcrs_minecraft_protocol::{
    Decode as DecodeTrait, Encode as EncodeTrait, Result, VarInt, VarLong,
};
use mcrs_minecraft_wire::{Decode, Encode};
use mcrs_minecraft_wire::{decode_registry_id, encode_registry_id};
use std::borrow::Cow;
use std::hash::Hash;
use std::io::Write;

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
    fn encode(&self, mut w: impl Write) -> Result<()> {
        VarInt(2048).encode(&mut w)?;
        w.write_all(&self.0)?;
        Ok(())
    }
}

impl<'a> DecodeTrait<'a> for LightChunk {
    fn decode(r: &mut &'a [u8]) -> Result<Self> {
        let len = VarInt::decode(r)?.0;
        ensure!(len == 2048, "expected light section length 2048, got {len}");
        let Some((bytes, rest)) = r.split_first_chunk::<2048>() else {
            bail!(
                "not enough data to decode light section (need 2048, have {})",
                r.len()
            );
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

fn encode_bit_set(words: &[u64], mut w: impl Write) -> Result<()> {
    let used = words
        .iter()
        .enumerate()
        .rev()
        .find(|&(_, &word)| word != 0)
        .map_or(0, |(index, &word)| {
            index * 8 + (8 - word.leading_zeros() as usize / 8)
        });
    VarInt(used as i32).encode(&mut w)?;
    let mut left = used;
    for word in words {
        let take = left.min(8);
        if let Some(bytes) = word.to_le_bytes().get(..take) {
            w.write_all(bytes)?;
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
    fn encode(&self, mut w: impl Write) -> Result<()> {
        encode_bit_set(&self.sky_light_mask, &mut w)?;
        encode_bit_set(&self.block_light_mask, &mut w)?;
        encode_bit_set(&self.empty_sky_light_mask, &mut w)?;
        encode_bit_set(&self.empty_block_light_mask, &mut w)?;
        self.sky_light_arrays.encode(&mut w)?;
        self.block_light_arrays.encode(&mut w)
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
    fn encode(&self, mut w: impl Write) -> Result<()> {
        self.packed_xz.encode(&mut w)?;
        self.y.encode(&mut w)?;
        self.kind.encode(&mut w)?;
        if self.data.is_empty() {
            END_ID.encode(w)
        } else {
            self.data.encode(w)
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
    fn encode(&self, w: impl Write) -> Result<()> {
        VarLong(self.0 as _).encode(w)
    }
}

impl mcrs_minecraft_protocol::Decode<'_> for ChunkBlockUpdateEntry {
    fn decode(r: &mut &[u8]) -> Result<Self> {
        Ok(ChunkBlockUpdateEntry(VarLong::decode(r)?.0 as _))
    }
}

pub fn encode_container<V: SectionEntry + Hash + Eq, const DIM: usize>(
    container: &PalettedContainer<V, DIM>,
    direct_bits: u32,
    mut w: impl Write,
) -> Result<()> {
    const { assert!(DIM == V::Section::SIZE) };
    let data = match container {
        PalettedContainer::Homogeneous(value) => {
            0u8.encode(&mut w)?;
            return encode_registry_id((*value).into(), w);
        }
        PalettedContainer::Heterogeneous(data) => data,
    };
    match V::Section::network_form(data.entries().len(), direct_bits) {
        PaletteForm::Single => bail!("a heterogeneous container holds two values"),
        PaletteForm::Indirect { bits } => {
            let width = Bits::new(bits).context("a palette index is wider than 32 bits")?;
            (bits as u8).encode(&mut w)?;
            VarInt(data.entries().len() as i32).encode(&mut w)?;
            for entry in data.entries() {
                encode_registry_id(entry.value.into(), &mut w)?;
            }
            write_words(data.packed_index_words(width), w)
        }
        PaletteForm::Direct { bits } => {
            ensure!(
                (1..=16).contains(&bits),
                "a direct container cannot be packed at {bits} bits"
            );
            let width = Bits::new(bits).context("a direct container is wider than 32 bits")?;
            (bits as u8).encode(&mut w)?;
            let cells = data.cube().as_flattened().as_flattened();
            let words =
                PackedArray::pack_words(width, cells, |&value| u32::from(Into::<u16>::into(value)));
            write_words(words, w)
        }
    }
}

fn write_words(words: impl Iterator<Item = i64>, mut w: impl Write) -> Result<()> {
    for word in words {
        word.encode(&mut w)?;
    }
    Ok(())
}

pub fn decode_container<V: SectionValue + Hash + Eq + Default, const DIM: usize>(
    r: &mut &[u8],
    direct_bits: u32,
) -> Result<PalettedContainer<V, DIM>> {
    const { assert!(DIM == V::Section::SIZE) };
    let bits_per_entry = u8::decode(r)?;
    if bits_per_entry == 0 {
        return Ok(PalettedContainer::Homogeneous(read_id(r)?));
    }
    let storage_bits = V::Section::wire_storage_bits(bits_per_entry, direct_bits);
    let palette = if u32::from(bits_per_entry) <= V::Section::MAX_INDIRECT_BITS {
        let len = VarInt::decode(r)?.0;
        let len = usize::try_from(len)
            .ok()
            .with_context(|| format!("negative palette length {len}"))?;
        ensure!(
            len <= 1 << storage_bits,
            "a palette of {len} entries is wider than the {storage_bits} bits \
             the entries are stored at"
        );
        let mut entries = Vec::with_capacity(len);
        for index in 0..len {
            entries.push(read_id(r).with_context(|| format!("palette entry {index}"))?);
        }
        Some(entries)
    } else {
        ensure!(
            (1..=16).contains(&storage_bits),
            "a direct container cannot be packed at {storage_bits} bits"
        );
        None
    };

    let entry_count = V::Section::ENTRY_COUNT;
    let width = Bits::new(storage_bits)
        .with_context(|| format!("a container cannot be packed at {storage_bits} bits"))?;
    let words = PackedArray::packed_len(width, entry_count);
    ensure!(
        r.len() >= words * 8,
        "container of {bits_per_entry} bits per entry needs {words} packed longs, \
         but only {} bytes remain",
        r.len()
    );
    let packed = (0..words)
        .map(|_| i64::decode(r))
        .collect::<Result<Vec<_>>>()?;

    let wrong_length = |length: DataLength| {
        mcrs_minecraft_protocol::wire::Error::invalid(format!(
            "{} packed longs where {} fit",
            length.found, length.expected
        ))
    };
    let packed = PackedArray::new(width, &packed, entry_count).map_err(wrong_length)?;

    let mut cube = Box::new([[[V::default(); DIM]; DIM]; DIM]);
    let cells = cube.as_flattened_mut().as_flattened_mut();
    if let Some(entries) = palette {
        if let Some(index) = packed.first_entry_past(entries.len()) {
            bail!("palette index {index} of {}", entries.len());
        }
        packed
            .remap_into(&entries, cells)
            .map_err(|error| match error {
                RemapError::DataLength(length) => wrong_length(length),
                RemapError::PaletteIndex(index) => mcrs_minecraft_protocol::wire::Error::invalid(
                    format!("palette index {index} of {}", entries.len()),
                ),
            })?;
    } else {
        let mut ids = vec![0u16; entry_count];
        packed.unpack_into(&mut ids).map_err(wrong_length)?;
        for (cell, id) in cells.iter_mut().zip(ids) {
            *cell = V::from_registry_id(id)?;
        }
    }
    Ok(PalettedContainer::from_cube(cube))
}

fn read_id<V: SectionValue>(r: &mut &[u8]) -> Result<V> {
    V::from_registry_id(decode_registry_id(r)?)
}

#[derive(Clone, PartialEq, Debug)]
pub struct ChunkSection {
    pub non_empty_block_count: u16,
    pub fluid_count: u16,
    pub blocks: PalettedContainer<VoxelId, { Blocks::SIZE }>,
    pub biomes: PalettedContainer<u8, { Biomes::SIZE }>,
}

pub fn encode_section<B: SectionEntry<Section = Blocks> + Hash + Eq>(
    non_empty_block_count: u16,
    fluid_count: u16,
    blocks: &PalettedContainer<B, { Blocks::SIZE }>,
    biomes: &PalettedContainer<u8, { Biomes::SIZE }>,
    block_direct_bits: u32,
    biome_direct_bits: u32,
    mut w: impl Write,
) -> Result<()> {
    non_empty_block_count.encode(&mut w)?;
    fluid_count.encode(&mut w)?;
    encode_container(blocks, block_direct_bits, &mut w)?;
    encode_container(biomes, biome_direct_bits, w)
}

impl ChunkSection {
    pub fn read(r: &mut &[u8], block_direct_bits: u32, biome_direct_bits: u32) -> Result<Self> {
        Ok(Self {
            non_empty_block_count: u16::decode(r)?,
            fluid_count: u16::decode(r)?,
            blocks: decode_container(r, block_direct_bits)?,
            biomes: decode_container(r, biome_direct_bits)?,
        })
    }
}

impl ChunkData<'_> {
    pub fn sections(
        &self,
        section_count: usize,
        block_state_count: usize,
        biome_registry_len: usize,
    ) -> Result<Vec<ChunkSection>> {
        let block_direct_bits = direct_bits(block_state_count);
        let biome_direct_bits = direct_bits(biome_registry_len);
        let mut r = self.data;
        let sections = (0..section_count)
            .map(|index| {
                ChunkSection::read(&mut r, block_direct_bits, biome_direct_bits)
                    .with_context(|| format!("chunk section {index}"))
            })
            .collect::<Result<Vec<_>>>()?;
        ensure!(
            r.is_empty(),
            "{} bytes left over after {section_count} chunk sections",
            r.len()
        );
        Ok(sections)
    }
}
