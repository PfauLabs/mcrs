use std::fmt;
use std::hash::Hash;

use mcrs_minecraft_wire::{Decode, Encode, ErrorKind, Sink, VarInt};
use mcrs_voxel::BlockStateId;

use crate::section::{Biomes, Blocks, SectionKind};
use crate::{Bits, DataLength, PackedArray, PalettedContainer, VoxelId};

const MAX_DIRECT_BITS: u32 = 16;

const MAX_PALETTE_LEN: usize = 1 << 8;

pub fn direct_bits(registry_len: usize) -> u32 {
    PackedArray::bits_for(registry_len)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PaletteForm {
    Single,
    Indirect { bits: u32 },
    Direct { bits: u32 },
}

impl PaletteForm {
    pub fn of<K: SectionKind>(palette_len: usize, direct_bits: u32) -> Self {
        match PackedArray::bits_for(palette_len) {
            0 => Self::Single,
            bits if bits <= K::MAX_INDIRECT_BITS && palette_len <= MAX_PALETTE_LEN => {
                Self::Indirect {
                    bits: bits.max(K::MIN_INDIRECT_BITS),
                }
            }
            _ => Self::Direct { bits: direct_bits },
        }
    }

    fn declared<K: SectionKind>(declared: u8, direct: DirectWidth) -> Self {
        match u32::from(declared) {
            0 => Self::Single,
            bits if bits <= K::MAX_INDIRECT_BITS => Self::Indirect {
                bits: bits.max(K::MIN_INDIRECT_BITS),
            },
            bits => Self::Direct {
                bits: match direct {
                    DirectWidth::Declared => bits,
                    DirectWidth::Registry(registry) => registry,
                },
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirectWidth {
    Declared,
    Registry(u32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WordCount {
    #[default]
    Implied,
    Written,
}

impl WordCount {
    fn write(self, len: usize, out: &mut impl Sink) -> Result<(), ContainerError> {
        match self {
            Self::Implied => Ok(()),
            Self::Written => write_var_int(
                i32::try_from(len).map_err(|_| ContainerError::Truncated)?,
                out,
            ),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WireLayout {
    pub direct_bits: Option<u32>,
    pub words: WordCount,
}

pub trait SectionEntry: Copy + Into<u16> {
    type Section: SectionKind;
}

pub trait SectionValue: SectionEntry {
    fn from_registry_id(id: u16) -> Option<Self>;
}

impl SectionEntry for BlockStateId {
    type Section = Blocks;
}

impl SectionEntry for VoxelId {
    type Section = Blocks;
}

impl SectionValue for VoxelId {
    fn from_registry_id(id: u16) -> Option<Self> {
        Some(VoxelId(id))
    }
}

impl SectionEntry for u8 {
    type Section = Biomes;
}

impl SectionValue for u8 {
    fn from_registry_id(id: u16) -> Option<Self> {
        u8::try_from(id).ok()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContainerError {
    Truncated,
    VarInt,
    NegativePaletteLength(i32),
    PaletteWidth { len: usize, bits: u32 },
    RegistryId(i32),
    Value(u16),
    Width(u32),
    PaletteIndex { index: u16, len: usize },
    DataLength(DataLength),
    CellCount { found: usize, expected: usize },
    MappedWidth { id: u16, bits: u32 },
}

impl fmt::Display for ContainerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Truncated => f.write_str("the input ends inside a paletted container"),
            Self::VarInt => f.write_str("a variable-length integer is longer than five bytes"),
            Self::NegativePaletteLength(len) => write!(f, "negative palette length {len}"),
            Self::PaletteWidth { len, bits } => write!(
                f,
                "a palette of {len} entries is wider than the {bits} bits the entries are stored at"
            ),
            Self::RegistryId(id) => write!(f, "registry id {id} is outside 0..=65535"),
            Self::Value(id) => write!(f, "registry id {id} is outside the values of the container"),
            Self::Width(bits) => write!(f, "a container cannot be packed at {bits} bits"),
            Self::PaletteIndex { index, len } => write!(f, "palette index {index} of {len}"),
            Self::DataLength(length) => write!(
                f,
                "{} packed longs where {} fit",
                length.found, length.expected
            ),
            Self::CellCount { found, expected } => {
                write!(f, "{found} cells where a container holds {expected}")
            }
            Self::MappedWidth { id, bits } => write!(f, "id {id} does not fit in {bits} bits"),
        }
    }
}

impl std::error::Error for ContainerError {}

impl From<ContainerError> for mcrs_minecraft_wire::Error {
    fn from(error: ContainerError) -> Self {
        match error {
            ContainerError::Truncated => ErrorKind::UnexpectedEnd.into(),
            ContainerError::VarInt => ErrorKind::VarIntTooLong.into(),
            ContainerError::NegativePaletteLength(len) => ErrorKind::NegativeLength(len).into(),
            ContainerError::PaletteWidth { .. } => {
                Self::invalid("a palette is wider than the bits of its entries")
            }
            ContainerError::RegistryId(value) => ErrorKind::OutOfRange {
                what: "registry id",
                value,
            }
            .into(),
            ContainerError::Value(id) => ErrorKind::OutOfRange {
                what: "container value",
                value: i32::from(id),
            }
            .into(),
            ContainerError::Width(_) => Self::invalid("a container cannot be packed at its width"),
            ContainerError::PaletteIndex { index, .. } => ErrorKind::OutOfRange {
                what: "palette index",
                value: i32::from(index),
            }
            .into(),
            ContainerError::DataLength(_) => {
                Self::invalid("the packed longs do not fit the container")
            }
            ContainerError::CellCount { .. } => {
                Self::invalid("the cell count does not fit the container")
            }
            ContainerError::MappedWidth { id, .. } => ErrorKind::OutOfRange {
                what: "mapped id",
                value: i32::from(id),
            }
            .into(),
        }
    }
}

#[derive(Debug)]
pub enum MapError<E> {
    Map(E),
    Container(ContainerError),
}

#[derive(Debug, Clone)]
pub struct WireContainer<'a> {
    declared: u8,
    palette: WirePalette<'a>,
    form: Form<'a>,
}

#[derive(Debug, Clone, Copy)]
enum Form<'a> {
    Single { id: u16, entry_count: usize },
    Indirect(PackedWords<'a>),
    Direct(PackedWords<'a>),
}

#[derive(Debug, Clone, Copy)]
struct WirePalette<'a> {
    len: usize,
    bytes: &'a [u8],
}

#[derive(Debug, Clone, Copy)]
struct PackedWords<'a> {
    bits: Bits,
    entry_count: usize,
    bytes: &'a [u8],
}

impl<'a> WireContainer<'a> {
    pub fn read<K: SectionKind>(
        input: &mut &'a [u8],
        direct: DirectWidth,
    ) -> Result<Self, ContainerError> {
        let (&declared, rest) = input.split_first().ok_or(ContainerError::Truncated)?;
        *input = rest;
        let mut palette = WirePalette::EMPTY;
        let form = match PaletteForm::declared::<K>(declared, direct) {
            PaletteForm::Single => Form::Single {
                id: read_registry_id(input)?,
                entry_count: K::ENTRY_COUNT,
            },
            PaletteForm::Indirect { bits } => {
                palette = WirePalette::read(input, bits)?;
                Form::Indirect(PackedWords::read(input, bits, K::ENTRY_COUNT)?)
            }
            PaletteForm::Direct { bits } => {
                Form::Direct(PackedWords::read_direct(input, bits, K::ENTRY_COUNT)?)
            }
        };
        Ok(Self {
            declared,
            palette,
            form,
        })
    }

    pub fn single(&self) -> Option<u16> {
        match self.form {
            Form::Single { id, .. } => Some(id),
            Form::Indirect(_) | Form::Direct(_) => None,
        }
    }

    pub fn holds(&self, mut wanted: impl FnMut(u16) -> bool) -> bool {
        match self.form {
            Form::Single { id, .. } => wanted(id),
            Form::Indirect(_) => self.palette.ids().any(wanted),
            Form::Direct(words) => words.ids().any(wanted),
        }
    }

    pub fn unpack(&self, cells: &mut [u16]) -> Result<(), ContainerError> {
        match self.form {
            Form::Single { id, entry_count } => {
                if cells.len() != entry_count {
                    return Err(ContainerError::CellCount {
                        found: cells.len(),
                        expected: entry_count,
                    });
                }
                cells.fill(id);
                Ok(())
            }
            Form::Indirect(words) => {
                words.unpack(cells)?;
                let mut ids = [0u16; MAX_PALETTE_LEN];
                for (slot, id) in ids.iter_mut().zip(self.palette.ids()) {
                    *slot = id;
                }
                let ids = ids.get(..self.palette.len).unwrap_or_default();
                for cell in cells {
                    *cell = ids.get(usize::from(*cell)).copied().ok_or(
                        ContainerError::PaletteIndex {
                            index: *cell,
                            len: ids.len(),
                        },
                    )?;
                }
                Ok(())
            }
            Form::Direct(words) => words.unpack(cells),
        }
    }

    pub fn write_mapped<E>(
        &self,
        out: &mut impl Sink,
        WireLayout {
            direct_bits,
            words: count,
        }: WireLayout,
        mut map: impl FnMut(u16) -> Result<u16, E>,
    ) -> Result<(), MapError<E>> {
        match self.form {
            Form::Single { id, .. } => {
                let id = map(id).map_err(MapError::Map)?;
                write_single(id, out).map_err(MapError::Container)?;
                count.write(0, out).map_err(MapError::Container)
            }
            Form::Indirect(words) => {
                out.put(&[self.declared]);
                write_len(self.palette.len, u32::from(self.declared), out)
                    .map_err(MapError::Container)?;
                for id in self.palette.ids() {
                    let id = map(id).map_err(MapError::Map)?;
                    write_var_int(i32::from(id), out).map_err(MapError::Container)?;
                }
                let words_len = words.bytes.len() / size_of::<u64>();
                count.write(words_len, out).map_err(MapError::Container)?;
                out.put(words.bytes);
                Ok(())
            }
            Form::Direct(words) => {
                let (declared, target) = match direct_bits {
                    Some(bits) => (
                        bits,
                        Bits::new(bits).ok_or(MapError::Container(ContainerError::Width(bits)))?,
                    ),
                    None => (u32::from(self.declared), words.bits),
                };
                write_width(declared, out).map_err(MapError::Container)?;
                let words_len = PackedArray::packed_len(target, words.entry_count);
                count.write(words_len, out).map_err(MapError::Container)?;
                words.write_mapped(out, target, map)
            }
        }
    }

    fn to_container<V: SectionValue + Hash + Eq + Default, const DIM: usize>(
        &self,
    ) -> Result<PalettedContainer<V, DIM>, ContainerError> {
        match self.form {
            Form::Single { id, .. } => Ok(PalettedContainer::Homogeneous(value_of(id)?)),
            Form::Indirect(words) => {
                let entries = self
                    .palette
                    .ids()
                    .map(value_of)
                    .collect::<Result<Vec<V>, _>>()?;
                words.to_container(|index| {
                    entries
                        .get(usize::from(index))
                        .copied()
                        .ok_or(ContainerError::PaletteIndex {
                            index,
                            len: entries.len(),
                        })
                })
            }
            Form::Direct(words) => words.to_container(value_of),
        }
    }
}

impl<'a> WirePalette<'a> {
    const EMPTY: Self = Self { len: 0, bytes: &[] };

    fn read(input: &mut &'a [u8], bits: u32) -> Result<Self, ContainerError> {
        let raw = read_var_int(input)?;
        let len = usize::try_from(raw).map_err(|_| ContainerError::NegativePaletteLength(raw))?;
        if len > 1 << bits || len > MAX_PALETTE_LEN {
            return Err(ContainerError::PaletteWidth { len, bits });
        }
        let start = *input;
        for _ in 0..len {
            read_registry_id(input)?;
        }
        let read = start.len().saturating_sub(input.len());
        let bytes = start.get(..read).unwrap_or_default();
        Ok(Self { len, bytes })
    }

    fn ids(&self) -> impl Iterator<Item = u16> + use<'a> {
        let mut input = self.bytes;
        (0..self.len).map_while(move |_| read_registry_id(&mut input).ok())
    }
}

impl<'a> PackedWords<'a> {
    fn read(input: &mut &'a [u8], bits: u32, entry_count: usize) -> Result<Self, ContainerError> {
        let width = Bits::new(bits).ok_or(ContainerError::Width(bits))?;
        let len = PackedArray::packed_len(width, entry_count)
            .checked_mul(8)
            .ok_or(ContainerError::Truncated)?;
        let (bytes, rest) = input
            .split_at_checked(len)
            .ok_or(ContainerError::Truncated)?;
        *input = rest;
        Ok(Self {
            bits: width,
            entry_count,
            bytes,
        })
    }

    fn read_direct(
        input: &mut &'a [u8],
        bits: u32,
        entry_count: usize,
    ) -> Result<Self, ContainerError> {
        if !(1..=MAX_DIRECT_BITS).contains(&bits) {
            return Err(ContainerError::Width(bits));
        }
        Self::read(input, bits, entry_count)
    }

    fn to_container<V: SectionValue + Hash + Eq + Default, const DIM: usize>(
        self,
        mut value: impl FnMut(u16) -> Result<V, ContainerError>,
    ) -> Result<PalettedContainer<V, DIM>, ContainerError> {
        let mut entries = [[[0u16; DIM]; DIM]; DIM];
        let entries = entries.as_flattened_mut().as_flattened_mut();
        self.unpack(entries)?;
        let mut cube = Box::new([[[V::default(); DIM]; DIM]; DIM]);
        let cells = cube.as_flattened_mut().as_flattened_mut();
        for (cell, &entry) in cells.iter_mut().zip(entries.iter()) {
            *cell = value(entry)?;
        }
        Ok(PalettedContainer::from_cube(&cube))
    }

    fn ids(self) -> impl Iterator<Item = u16> + use<'a> {
        let bits = self.bits.get();
        let per_long = self.bits.entries_per_long().get();
        let mask = (1u64 << bits) - 1;
        let words = self.bytes.as_chunks::<8>().0.iter();
        words
            .flat_map(move |word| {
                let packed = u64::from_be_bytes(*word);
                (0..per_long).map(move |slot| (packed >> (slot as u32 * bits) & mask) as u16)
            })
            .take(self.entry_count)
    }

    fn unpack(self, cells: &mut [u16]) -> Result<(), ContainerError> {
        if cells.len() != self.entry_count {
            return Err(ContainerError::CellCount {
                found: cells.len(),
                expected: self.entry_count,
            });
        }
        PackedArray::unpack_be_bytes(self.bits, self.bytes, cells)
            .map_err(ContainerError::DataLength)
    }

    fn write_mapped<E>(
        self,
        out: &mut impl Sink,
        target: Bits,
        mut map: impl FnMut(u16) -> Result<u16, E>,
    ) -> Result<(), MapError<E>> {
        let per_long = self.bits.entries_per_long().get();
        let bits = self.bits.get();
        let mask = (1u64 << bits) - 1;
        let target_per_long = target.entries_per_long().get();
        let target_bits = target.get();
        let target_mask = (1u64 << target_bits) - 1;
        let mut left = self.entry_count;
        let mut mapped = 0u64;
        let mut slot = 0usize;
        for word in self.bytes.as_chunks::<8>().0 {
            let mut packed = u64::from_be_bytes(*word);
            for _ in 0..per_long.min(left) {
                let id = map((packed & mask) as u16).map_err(MapError::Map)?;
                if u64::from(id) > target_mask {
                    return Err(MapError::Container(ContainerError::MappedWidth {
                        id,
                        bits: target_bits,
                    }));
                }
                mapped |= u64::from(id) << (slot as u32 * target_bits);
                packed >>= bits;
                slot += 1;
                left = left.saturating_sub(1);
                if slot == target_per_long || left == 0 {
                    out.put(&mapped.to_be_bytes());
                    mapped = 0;
                    slot = 0;
                }
            }
        }
        Ok(())
    }
}

pub fn encode_container<V: SectionEntry + Hash + Eq, const DIM: usize>(
    container: &PalettedContainer<V, DIM>,
    direct_bits: u32,
    out: &mut impl Sink,
) -> Result<(), ContainerError> {
    const { assert!(DIM == V::Section::SIZE) };
    let data = match container {
        PalettedContainer::Homogeneous(value) => return write_single((*value).into(), out),
        PalettedContainer::Heterogeneous(data) => data,
    };
    match PaletteForm::of::<V::Section>(data.entries().len(), direct_bits) {
        PaletteForm::Single => Err(ContainerError::Width(0)),
        PaletteForm::Indirect { bits } => {
            let width = Bits::new(bits).ok_or(ContainerError::Width(bits))?;
            write_width(bits, out)?;
            write_len(data.entries().len(), bits, out)?;
            for entry in data.entries() {
                write_var_int(i32::from(entry.value.into()), out)?;
            }
            write_words(data.packed_index_words(width), out);
            Ok(())
        }
        PaletteForm::Direct { bits } => {
            let width = direct_width(bits)?;
            let cells = data.cube().as_flattened().as_flattened();
            fits_width(cells.iter().map(|&value| value.into()), bits)?;
            write_width(bits, out)?;
            let words =
                PackedArray::pack_words(width, cells, |&value| u32::from(Into::<u16>::into(value)));
            write_words(words, out);
            Ok(())
        }
    }
}

pub fn decode_container<V: SectionValue + Hash + Eq + Default, const DIM: usize>(
    r: &mut &[u8],
    direct_bits: u32,
) -> Result<PalettedContainer<V, DIM>, ContainerError> {
    const { assert!(DIM == V::Section::SIZE) };
    WireContainer::read::<V::Section>(r, DirectWidth::Registry(direct_bits))?.to_container()
}

pub fn encode_cells<K: SectionKind, const N: usize>(
    cells: &[u16; N],
    direct_bits: u32,
    out: &mut impl Sink,
) -> Result<(), ContainerError> {
    const { assert!(N == K::ENTRY_COUNT) };
    let mut palette = [0u16; N];
    let mut len = 0usize;
    let mut indices = [0u16; N];
    let full = ContainerError::PaletteWidth {
        len: N,
        bits: K::MAX_INDIRECT_BITS,
    };
    for (cell, index) in cells.iter().zip(&mut indices) {
        let known = palette.get(..len).unwrap_or_default();
        let at = known.iter().position(|entry| entry == cell).unwrap_or(len);
        if at == len {
            *palette.get_mut(at).ok_or(full)? = *cell;
            len = at.checked_add(1).ok_or(full)?;
        }
        *index = u16::try_from(at).map_err(|_| full)?;
    }
    let palette = palette.get(..len).unwrap_or_default();
    match PaletteForm::of::<K>(len, direct_bits) {
        PaletteForm::Single => write_single(
            palette.first().copied().ok_or(ContainerError::CellCount {
                found: 0,
                expected: N,
            })?,
            out,
        ),
        PaletteForm::Indirect { bits } => {
            let width = Bits::new(bits).ok_or(ContainerError::Width(bits))?;
            write_width(bits, out)?;
            write_len(len, bits, out)?;
            for id in palette {
                write_var_int(i32::from(*id), out)?;
            }
            write_words(
                PackedArray::pack_words(width, &indices, |&index| u32::from(index)),
                out,
            );
            Ok(())
        }
        PaletteForm::Direct { bits } => {
            let width = direct_width(bits)?;
            fits_width(cells.iter().copied(), bits)?;
            write_width(bits, out)?;
            write_words(
                PackedArray::pack_words(width, cells, |&cell| u32::from(cell)),
                out,
            );
            Ok(())
        }
    }
}

fn value_of<V: SectionValue>(id: u16) -> Result<V, ContainerError> {
    V::from_registry_id(id).ok_or(ContainerError::Value(id))
}

fn fits_width(mut ids: impl Iterator<Item = u16>, bits: u32) -> Result<(), ContainerError> {
    match ids.find(|&id| u32::from(id) >> bits != 0) {
        Some(id) => Err(ContainerError::MappedWidth { id, bits }),
        None => Ok(()),
    }
}

fn direct_width(bits: u32) -> Result<Bits, ContainerError> {
    if !(1..=MAX_DIRECT_BITS).contains(&bits) {
        return Err(ContainerError::Width(bits));
    }
    Bits::new(bits).ok_or(ContainerError::Width(bits))
}

fn read_var_int(input: &mut &[u8]) -> Result<i32, ContainerError> {
    VarInt::decode(input)
        .map(|VarInt(value)| value)
        .map_err(|error| match error.kind {
            ErrorKind::UnexpectedEnd => ContainerError::Truncated,
            _ => ContainerError::VarInt,
        })
}

fn read_registry_id(input: &mut &[u8]) -> Result<u16, ContainerError> {
    let raw = read_var_int(input)?;
    u16::try_from(raw).map_err(|_| ContainerError::RegistryId(raw))
}

fn write_single(id: u16, out: &mut impl Sink) -> Result<(), ContainerError> {
    out.put(&[0]);
    write_var_int(i32::from(id), out)
}

fn write_width(bits: u32, out: &mut impl Sink) -> Result<(), ContainerError> {
    out.put(&[u8::try_from(bits).map_err(|_| ContainerError::Width(bits))?]);
    Ok(())
}

fn write_len(len: usize, bits: u32, out: &mut impl Sink) -> Result<(), ContainerError> {
    write_var_int(
        i32::try_from(len).map_err(|_| ContainerError::PaletteWidth { len, bits })?,
        out,
    )
}

fn write_var_int(value: i32, out: &mut impl Sink) -> Result<(), ContainerError> {
    VarInt(value)
        .encode(out)
        .map_err(|_| ContainerError::VarInt)
}

fn write_words(words: impl Iterator<Item = i64>, out: &mut impl Sink) {
    for word in words {
        out.put(&word.to_be_bytes());
    }
}
