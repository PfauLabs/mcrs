use std::collections::HashMap;

use mcrs_minecraft_chunk::VoxelId;
use mcrs_minecraft_random::fnv1a;
use mcrs_minecraft_registry_fixtures::{corpus, corpus_state_of};

use crate::fault::{Checked, OrFault};

pub(crate) const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x100_0000_01b3;

pub(crate) fn mix(hash: u64, value: u64) -> u64 {
    (hash ^ value).wrapping_mul(FNV_PRIME)
}

pub(crate) fn block_key(keys: &mut HashMap<u16, u64>, state: VoxelId) -> Checked<u64> {
    if let Some(&key) = keys.get(&state.0) {
        return Ok(key);
    }
    let id = corpus_state_of(state).or_fault("a voxel of the column is a state of the corpus")?;
    let block = corpus()
        .owner(id)
        .or_fault("a state of the corpus has an owner")?;
    let name = fnv1a(block.identifier.as_str().as_bytes());
    let key = mix(name, u64::from(id.number() - block.base_state_id.number()));
    keys.insert(state.0, key);
    Ok(key)
}

pub(crate) fn assert_pinned<T: PartialEq + std::fmt::Debug>(got: Vec<(String, T)>, pinned: &[T]) {
    assert_eq!(got.len(), pinned.len(), "the number of pinned sets");
    let moved: Vec<String> = got
        .iter()
        .zip(pinned)
        .filter(|((_, got), pinned)| got != *pinned)
        .map(|((label, got), pinned)| format!("{label}: pinned {pinned:?}, now {got:?}"))
        .collect();
    assert!(moved.is_empty(), "{}", moved.join("\n"));
}
