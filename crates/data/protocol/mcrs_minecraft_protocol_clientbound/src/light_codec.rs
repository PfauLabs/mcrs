use crate::chunk::{LightChunk, LightData};
use mcrs_minecraft_protocol::wire::Site;
use mcrs_minecraft_protocol::{Error, Result};
use std::slice;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RowLight<'a> {
    Unchanged,
    Empty,
    Filled(&'a LightChunk),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum RowState {
    Unchanged,
    Empty,
    Filled,
}

impl RowState {
    fn view<'a>(self, payloads: &mut slice::Iter<'a, LightChunk>) -> RowLight<'a> {
        match self {
            RowState::Unchanged => RowLight::Unchanged,
            RowState::Empty => RowLight::Empty,
            RowState::Filled => payloads
                .next()
                .map_or(RowLight::Unchanged, RowLight::Filled),
        }
    }
}

pub struct ColumnLight {
    states: Vec<[RowState; 2]>,
    sky: Vec<LightChunk>,
    block: Vec<LightChunk>,
}

impl ColumnLight {
    pub fn rows(&self) -> impl Iterator<Item = [RowLight<'_>; 2]> {
        let mut sky = self.sky.iter();
        let mut block = self.block.iter();
        self.states.iter().map(move |[sky_state, block_state]| {
            [sky_state.view(&mut sky), block_state.view(&mut block)]
        })
    }
}

pub fn unpack_light_data(data: LightData<'_>, rows: usize) -> Result<ColumnLight> {
    let mut states = vec![[RowState::Unchanged; 2]; rows];
    unpack_layer(
        &data.sky_light_mask,
        &data.empty_sky_light_mask,
        data.sky_light_arrays.len(),
        states.iter_mut().map(|[sky, _]| sky),
    )
    .map_err(|error| {
        error.at(&Site {
            owner: "LightData",
            field: "sky light",
        })
    })?;
    unpack_layer(
        &data.block_light_mask,
        &data.empty_block_light_mask,
        data.block_light_arrays.len(),
        states.iter_mut().map(|[_, block]| block),
    )
    .map_err(|error| {
        error.at(&Site {
            owner: "LightData",
            field: "block light",
        })
    })?;
    Ok(ColumnLight {
        states,
        sky: data.sky_light_arrays.into_owned(),
        block: data.block_light_arrays.into_owned(),
    })
}

fn unpack_layer<'s>(
    mask: &[u64],
    empty_mask: &[u64],
    payloads: usize,
    layer: impl ExactSizeIterator<Item = &'s mut RowState>,
) -> Result<()> {
    let rows = layer.len();
    if any_bit_from(mask, rows) || any_bit_from(empty_mask, rows) {
        return Err(Error::invalid(
            "a mask bit is set past the rows of the column",
        ));
    }

    let mut taken = 0usize;
    for (bit_idx, state) in layer.enumerate() {
        *state = match (bit_is_set(mask, bit_idx), bit_is_set(empty_mask, bit_idx)) {
            (true, true) => return Err(Error::invalid("a row is both populated and empty")),
            (true, false) => {
                if taken >= payloads {
                    return Err(Error::invalid("a populated row has no payload"));
                }
                taken += 1;
                RowState::Filled
            }
            (false, true) => RowState::Empty,
            (false, false) => RowState::Unchanged,
        };
    }

    if taken != payloads {
        return Err(Error::invalid(
            "payloads are left over after the populated rows",
        ));
    }
    Ok(())
}

fn bit_is_set(mask: &[u64], bit_idx: usize) -> bool {
    mask.get(bit_idx / 64)
        .is_some_and(|word| word >> (bit_idx % 64) & 1 == 1)
}

fn any_bit_from(mask: &[u64], bit_idx: usize) -> bool {
    let word_idx = bit_idx / 64;
    mask.get(word_idx)
        .is_some_and(|word| word >> (bit_idx % 64) != 0)
        || mask
            .get(word_idx + 1..)
            .is_some_and(|rest| rest.iter().any(|word| *word != 0))
}
