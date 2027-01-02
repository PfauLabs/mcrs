use mcrs_minecraft_anvil::section_row;
use mcrs_minecraft_chunk::{LightLayer, LightStorage};
use mcrs_minecraft_numeric::Divisor;
use mcrs_minecraft_protocol_clientbound::chunk::{LightChunk, LightData};
use std::borrow::Cow;
use std::num::NonZeroUsize;

use mcrs_minecraft_anvil::StoredColumn;

#[derive(Clone, Copy, Debug)]
pub(crate) struct SectionLight<'a> {
    pub(crate) y: i32,
    pub(crate) light: &'a LightStorage,
}

#[derive(Debug)]
pub(crate) struct LayerPacker {
    mask: Vec<u64>,
    empty_mask: Vec<u64>,
    arrays: Vec<LightChunk>,
}

impl LayerPacker {
    fn with_capacity(rows: usize) -> Self {
        Self {
            mask: Vec::new(),
            empty_mask: Vec::new(),
            arrays: Vec::with_capacity(rows),
        }
    }

    fn push(&mut self, row: usize, light: Option<&LightStorage>) {
        match light {
            None | Some(LightStorage::Empty) | Some(LightStorage::Uniform(0)) => {
                set_bit(&mut self.empty_mask, row);
            }
            Some(LightStorage::Uniform(n)) => {
                set_bit(&mut self.mask, row);
                self.arrays.push(LightChunk([n | n << 4; 2048]));
            }
            Some(LightStorage::Dense(arr)) => {
                set_bit(&mut self.mask, row);
                self.arrays.push(LightChunk(*arr.0));
            }
        }
    }
}

fn light_data(block: LayerPacker, sky: LayerPacker) -> LightData<'static> {
    LightData {
        sky_light_mask: Cow::Owned(sky.mask),
        block_light_mask: Cow::Owned(block.mask),
        empty_sky_light_mask: Cow::Owned(sky.empty_mask),
        empty_block_light_mask: Cow::Owned(block.empty_mask),
        sky_light_arrays: Cow::Owned(sky.arrays),
        block_light_arrays: Cow::Owned(block.arrays),
    }
}

#[inline]
fn set_bit(mask: &mut Vec<u64>, bit_idx: usize) {
    let word_idx = bit_idx / 64;
    let bit = bit_idx % 64;
    if mask.len() <= word_idx {
        mask.resize(word_idx + 1, 0);
    }
    if let Some(word) = mask.get_mut(word_idx) {
        *word |= 1u64 << bit;
    }
}

const MASK_WORD_BITS: NonZeroUsize = NonZeroUsize::new(64).unwrap();

pub fn build_fullbright_light_data(rows: usize) -> LightData<'static> {
    let words = Divisor::<NonZeroUsize>::new(MASK_WORD_BITS).div_ceil(rows);
    let all_rows: Vec<u64> = (0..words)
        .map(|word| u64::MAX >> (64 - (rows - word * 64).min(64)))
        .collect();
    LightData {
        sky_light_mask: Cow::Owned(all_rows.clone()),
        block_light_mask: Cow::Owned(vec![0; words]),
        empty_sky_light_mask: Cow::Owned(vec![0; words]),
        empty_block_light_mask: Cow::Owned(all_rows),
        sky_light_arrays: Cow::Owned(vec![LightChunk([0xff; 2048]); rows]),
        block_light_arrays: Cow::Owned(Vec::new()),
    }
}

pub(crate) fn build_delta_light_data(
    min_section_y: i32,
    has_sky_light: bool,
    block: &mut [SectionLight<'_>],
    sky: &mut [SectionLight<'_>],
) -> LightData<'static> {
    light_data(
        pack_sections(min_section_y, has_sky_light, block, LightLayer::Block),
        pack_sections(min_section_y, has_sky_light, sky, LightLayer::Sky),
    )
}

fn pack_sections(
    min_section_y: i32,
    has_sky_light: bool,
    sections: &mut [SectionLight<'_>],
    layer: LightLayer,
) -> LayerPacker {
    sections.sort_unstable_by_key(|section| section.y);
    let lit = has_sky_light || !matches!(layer, LightLayer::Sky);
    let mut packer = LayerPacker::with_capacity(sections.len());
    for section in sections.iter() {
        let row = section_row(min_section_y, section.y).and_then(|index| index.checked_add(1));
        if let Some(row) = row {
            packer.push(row, lit.then_some(section.light));
        }
    }
    packer
}

pub(crate) fn build_stored_light_data(
    stored: &StoredColumn,
    has_sky_light: bool,
) -> LightData<'static> {
    let rows = stored.sections.len() + 2;
    let mut block = LayerPacker::with_capacity(rows);
    let mut sky = LayerPacker::with_capacity(rows);
    block.push(0, None);
    sky.push(0, None);
    for (row, section) in (1..).zip(&stored.sections) {
        block.push(row, section.block_light.as_ref().map(|light| &light.0));
        let sky_light = section.sky_light.as_ref().filter(|_| has_sky_light);
        sky.push(row, sky_light.map(|light| &light.0));
    }
    block.push(rows - 1, None);
    sky.push(
        rows - 1,
        has_sky_light.then_some(&LightStorage::Uniform(0xF)),
    );
    light_data(block, sky)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_chunk::SectionNibbles as LightNibbles;
    use mcrs_minecraft_protocol_clientbound::light_codec::{RowLight, unpack_light_data};
    use std::sync::Arc;

    const SECTIONS: usize = 5;
    const ROWS: usize = SECTIONS + 2;

    #[test]
    fn a_delta_carries_only_the_changed_rows() {
        let mut nibbles = LightNibbles::zeros();
        nibbles.set(1, 2, 3, 0xB);
        let dense = LightStorage::Dense(Arc::new(nibbles.clone()));
        let nibble_chunk = LightChunk(*nibbles.0);
        let full_chunk = LightChunk([0xFF; 2048]);
        let three_chunk = LightChunk([0x33; 2048]);
        let mut cases = vec![
            (
                true,
                2,
                LightLayer::Block,
                dense,
                Some(RowLight::Filled(&nibble_chunk)),
            ),
            (
                true,
                2,
                LightLayer::Block,
                LightStorage::Uniform(0),
                Some(RowLight::Empty),
            ),
            (
                true,
                1,
                LightLayer::Sky,
                LightStorage::Uniform(0xF),
                Some(RowLight::Filled(&full_chunk)),
            ),
            (false, 2, LightLayer::Sky, LightStorage::Uniform(0xF), None),
        ];
        for index in 0..SECTIONS {
            cases.push((
                true,
                index,
                LightLayer::Block,
                LightStorage::Uniform(0x3),
                Some(RowLight::Filled(&three_chunk)),
            ));
        }

        for (has_sky, index, layer, storage, expected) in cases {
            let what = format!("{layer:?} {storage:?} in section {index}, sky {has_sky}");
            let mut changed = [SectionLight {
                y: index as i32,
                light: &storage,
            }];
            let data = match layer {
                LightLayer::Block => build_delta_light_data(0, has_sky, &mut changed, &mut []),
                LightLayer::Sky => build_delta_light_data(0, has_sky, &mut [], &mut changed),
            };
            let arrays = match layer {
                LightLayer::Block => data.block_light_arrays.len(),
                LightLayer::Sky => data.sky_light_arrays.len(),
            };
            let unpacked = unpack_light_data(data, ROWS).expect("delta round-trips");
            let filled = unpacked
                .rows()
                .map(|[sky, block]| match layer {
                    LightLayer::Block => block,
                    LightLayer::Sky => sky,
                })
                .filter(|row| matches!(row, RowLight::Filled(_)))
                .count();
            assert_eq!(arrays, filled, "{what}: one array per filled row");

            let Some(expected) = expected else {
                assert_eq!(arrays, 0, "{what}: no payload");
                continue;
            };
            let changed_row = index + 1;
            for (row, [sky, block]) in unpacked.rows().enumerate() {
                let (sky_expected, block_expected) = match layer {
                    LightLayer::Block => (RowLight::Unchanged, expected),
                    LightLayer::Sky => (expected, RowLight::Unchanged),
                };
                let unchanged = RowLight::Unchanged;
                let (sky_expected, block_expected) = if row == changed_row {
                    (sky_expected, block_expected)
                } else {
                    (unchanged, unchanged)
                };
                assert_eq!(block, block_expected, "{what}: block row {row}");
                assert_eq!(sky, sky_expected, "{what}: sky row {row}");
            }
        }
    }
}
