#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DataLength {
    pub found: usize,
    pub expected: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemapError {
    DataLength(DataLength),
    PaletteIndex(u16),
}

impl From<DataLength> for RemapError {
    fn from(e: DataLength) -> Self {
        Self::DataLength(e)
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PackedArray<'a> {
    bits: u32,
    words: &'a [i64],
    entry_count: usize,
}

impl<'a> PackedArray<'a> {
    pub fn new(bits: u32, words: &'a [i64], entry_count: usize) -> Result<Self, DataLength> {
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
    pub const fn entries_per_long(bits: u32) -> usize {
        64 / bits as usize
    }

    #[inline]
    #[must_use]
    pub const fn packed_len(bits: u32, entry_count: usize) -> usize {
        entry_count.div_ceil(Self::entries_per_long(bits))
    }

    pub fn pack_from<T>(bits: u32, cells: &[T], id: impl FnMut(&T) -> u32) -> Box<[i64]> {
        Self::pack_words(bits, cells, id).collect()
    }

    pub fn pack_words<'c, T>(
        bits: u32,
        cells: &'c [T],
        mut id: impl FnMut(&T) -> u32 + 'c,
    ) -> impl Iterator<Item = i64> + 'c {
        debug_assert!(
            (1..=32).contains(&bits),
            "an entry is 1 to 32 bits wide, not {bits}"
        );
        let per_long = Self::entries_per_long(bits);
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
            (1..=16).contains(&bits),
            "an entry that is read as u16 is 1 to 16 bits wide, not {bits}"
        );
        check_len(bits, words, out.len())?;
        let per_long = Self::entries_per_long(bits);
        let mask = (1u64 << bits) - 1;
        for (cells, &word) in out.chunks_mut(per_long).zip(words) {
            let mut word = word as u64;
            for cell in cells {
                *cell = (word & mask) as u16;
                word >>= bits;
            }
        }
        Ok(())
    }

    pub fn remap_into<T: Copy>(self, table: &[T], out: &mut [T]) -> Result<(), RemapError> {
        let Self { bits, words, .. } = self;
        check_len(bits, words, out.len())?;
        let per_long = Self::entries_per_long(bits);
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
        let per_long = Self::entries_per_long(bits);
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
            (1..=16).contains(&bits),
            "an entry that is read as u16 is 1 to 16 bits wide, not {bits}"
        );
        if limit >= 1usize << bits {
            return false;
        }
        let per_long = Self::entries_per_long(bits);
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

fn check_len(bits: u32, words: &[i64], entry_count: usize) -> Result<(), DataLength> {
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
