use core::num::{NonZeroU8, NonZeroU32, NonZeroUsize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataLength {
    pub found: usize,
    pub expected: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemapError {
    DataLength(DataLength),
    PaletteIndex(u16),
    Width(u32),
}

impl From<DataLength> for RemapError {
    fn from(e: DataLength) -> Self {
        Self::DataLength(e)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bits {
    width: NonZeroU8,
    per_long: NonZeroUsize,
}

impl Bits {
    pub const MAX: u32 = 32;

    #[must_use]
    pub fn new(width: u32) -> Option<Self> {
        if width > Self::MAX {
            return None;
        }
        Some(Self {
            width: NonZeroU8::new(u8::try_from(width).ok()?)?,
            per_long: NonZeroUsize::new(usize::try_from(64u32.checked_div(width)?).ok()?)?,
        })
    }

    #[must_use]
    pub const fn holding(max: NonZeroU32) -> Self {
        let width = NonZeroU8::MIN.saturating_add(max.ilog2() as u8);
        Self {
            width,
            per_long: NonZeroUsize::MIN.saturating_add(64 / width.get() as usize - 1),
        }
    }

    #[inline]
    #[must_use]
    pub const fn get(self) -> u32 {
        self.width.get() as u32
    }

    #[inline]
    #[must_use]
    pub const fn entries_per_long(self) -> NonZeroUsize {
        self.per_long
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PackedArray<'a> {
    bits: Bits,
    words: &'a [i64],
    entry_count: usize,
}

impl<'a> PackedArray<'a> {
    pub fn new(bits: Bits, words: &'a [i64], entry_count: usize) -> Result<Self, DataLength> {
        check_len(bits, words, entry_count)?;
        Ok(Self {
            bits,
            words,
            entry_count,
        })
    }

    #[inline]
    #[must_use]
    pub const fn bits_for(count: usize) -> u32 {
        match count {
            0 | 1 => 0,
            n => usize::BITS - (n - 1).leading_zeros(),
        }
    }

    #[inline]
    #[must_use]
    pub fn packed_len(bits: Bits, entry_count: usize) -> usize {
        let per_long = bits.entries_per_long();
        entry_count / per_long + usize::from(entry_count % per_long != 0)
    }

    pub fn pack_from<T>(bits: Bits, cells: &[T], id: impl FnMut(&T) -> u32) -> Box<[i64]> {
        Self::pack_words(bits, cells, id).collect()
    }

    pub fn pack_words<'c, T>(
        bits: Bits,
        cells: &'c [T],
        mut id: impl FnMut(&T) -> u32 + 'c,
    ) -> impl Iterator<Item = i64> + 'c {
        let per_long = bits.entries_per_long().get();
        let bits = bits.get();
        cells.chunks(per_long).map(move |chunk| {
            chunk.iter().enumerate().fold(0i64, |word, (slot, cell)| {
                let value = u64::from(id(cell));
                debug_assert!(value >> bits == 0, "{value} does not fit in {bits} bits");
                word | (value << (slot as u32 * bits)) as i64
            })
        })
    }

    pub fn unpack_into(self, out: &mut [u16]) -> Result<(), DataLength> {
        let Self { bits, words, .. } = self;
        debug_assert!(
            bits.get() <= 16,
            "an entry that is read as u16 is 1 to 16 bits wide, not {}",
            bits.get()
        );
        check_len(bits, words, out.len())?;
        unpack_lanes(bits, words.iter().map(|&word| word as u64), out);
        Ok(())
    }

    pub fn unpack_be_bytes(bits: Bits, bytes: &[u8], out: &mut [u16]) -> Result<(), DataLength> {
        debug_assert!(
            bits.get() <= 16,
            "an entry that is read as u16 is 1 to 16 bits wide, not {}",
            bits.get()
        );
        let (words, tail) = bytes.as_chunks::<8>();
        let expected = Self::packed_len(bits, out.len());
        if !tail.is_empty() || words.len() != expected {
            return Err(DataLength {
                found: words.len(),
                expected,
            });
        }
        unpack_lanes(
            bits,
            words.iter().map(|word| u64::from_be_bytes(*word)),
            out,
        );
        Ok(())
    }

    pub fn remap_into<T: Copy>(self, table: &[T], out: &mut [T]) -> Result<(), RemapError> {
        let Self { bits, words, .. } = self;
        check_len(bits, words, out.len())?;
        let per_long = bits.entries_per_long().get();
        let bits = bits.get();
        let mask = (1u64 << bits) - 1;
        for (cells, &word) in out.chunks_mut(per_long).zip(words) {
            let mut word = word as u64;
            for cell in cells {
                let entry = word & mask;
                let Some(&value) = table.get(entry as usize) else {
                    return Err(RemapError::PaletteIndex(entry as u16));
                };
                *cell = value;
                word >>= bits;
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn first_entry_past(self, limit: usize) -> Option<u16> {
        if !self.any_entry_past(limit) {
            return None;
        }
        let Self {
            bits,
            words,
            entry_count,
        } = self;
        let per_long = bits.entries_per_long().get();
        let bits = bits.get();
        let mask = (1u64 << bits) - 1;
        words
            .iter()
            .flat_map(|&word| {
                (0..per_long).map(move |slot| ((word as u64 >> (slot as u32 * bits)) & mask) as u16)
            })
            .take(entry_count)
            .find(|&e| e as usize >= limit)
    }

    pub(crate) fn any_entry_past(self, limit: usize) -> bool {
        let Self {
            bits,
            words,
            entry_count,
        } = self;
        debug_assert!(
            bits.get() <= 16,
            "an entry that is read as u16 is 1 to 16 bits wide, not {}",
            bits.get()
        );
        let per_long = bits.entries_per_long().get();
        let bits = bits.get();
        if limit >= 1usize << bits {
            return false;
        }
        let full = entry_count / per_long;
        let (lo_lanes, lo_carries, lo_addend) = even_lanes(bits, per_long, limit as u64);
        let (hi_lanes, hi_carries, hi_addend) = even_lanes(bits, per_long - 1, limit as u64);

        for &word in words.iter().take(full) {
            let word = word as u64;
            let lo = (word & lo_lanes) + lo_addend;
            let hi = ((word >> bits) & hi_lanes) + hi_addend;
            if lo & lo_carries != 0 || hi & hi_carries != 0 {
                return true;
            }
        }

        let tail = entry_count % per_long;
        if tail == 0 {
            return false;
        }
        let Some(&word) = words.get(full) else {
            return false;
        };
        let mask = (1u64 << bits) - 1;
        let mut word = word as u64;
        (0..tail).any(|_| {
            let lane = word & mask;
            word >>= bits;
            lane as usize >= limit
        })
    }
}

fn unpack_lanes(bits: Bits, words: impl Iterator<Item = u64>, out: &mut [u16]) {
    let per_long = bits.entries_per_long().get();
    let bits = bits.get();
    let mask = (1u64 << bits) - 1;
    for (cells, mut word) in out.chunks_mut(per_long).zip(words) {
        for cell in cells {
            *cell = (word & mask) as u16;
            word >>= bits;
        }
    }
}

fn check_len(bits: Bits, words: &[i64], entry_count: usize) -> Result<(), DataLength> {
    let expected = PackedArray::packed_len(bits, entry_count);
    if words.len() == expected {
        Ok(())
    } else {
        Err(DataLength {
            found: words.len(),
            expected,
        })
    }
}

fn even_lanes(bits: u32, lane_limit: usize, limit: u64) -> (u64, u64, u64) {
    let lane_mask = (1u64 << bits) - 1;
    let bump = (1u64 << bits) - limit;
    let (mut lanes, mut carries, mut addend) = (0u64, 0u64, 0u64);
    let mut lane = 0usize;
    while lane < lane_limit && (lane as u32 + 1) * bits <= 64 {
        let shift = lane as u32 * bits;
        lanes |= lane_mask << shift;
        carries |= 1u64 << (shift + bits);
        addend |= bump << shift;
        lane += 2;
    }
    (lanes, carries, addend)
}
