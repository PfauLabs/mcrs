#![cfg(test)]
#![expect(
    clippy::disallowed_macros,
    clippy::disallowed_types,
    reason = "test input is written as JSON"
)]

mod block_support;
mod connections;
mod placing;

use mcrs_minecraft_block::definition::BlockDefinitions;
use mcrs_minecraft_core::Direction;
use mcrs_voxel::{BlockPos, BlockStateId};

const P: BlockPos = BlockPos::new(0, 64, 0);

type Props<'a> = Vec<(&'a str, &'a str)>;

pub fn block_and_props(text: &str) -> Option<(&str, Vec<(&str, &str)>)> {
    let Some((block, props)) = text.trim().split_once('[') else {
        return Some((text.trim(), Vec::new()));
    };
    let props = props
        .strip_suffix(']')?
        .split(',')
        .map(|pair| {
            let (name, value) = pair.split_once('=')?;
            Some((name.trim(), value.trim()))
        })
        .collect::<Option<Vec<_>>>()?;
    Some((block, props))
}

pub fn block_state_in(blocks: &BlockDefinitions, text: &str) -> Option<BlockStateId> {
    let (name, props) = block_and_props(text)?;
    let entry = if name.contains(':') {
        blocks.block(name)?
    } else {
        blocks.block(&format!("minecraft:{name}"))?
    };
    props
        .into_iter()
        .try_fold(entry.default_state_id, |state, (key, value)| {
            entry.with_text(state, key, value)
        })
}

fn state(defs: &BlockDefinitions, text: &str) -> BlockStateId {
    block_state_in(defs, text).unwrap_or_else(|| panic!("bad block state {text:?}"))
}

fn around(blocks: &[(Direction, BlockStateId)]) -> Vec<(BlockPos, BlockStateId)> {
    blocks.iter().map(|(d, id)| (P + d.normal(), *id)).collect()
}
