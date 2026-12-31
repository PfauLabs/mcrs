use mcrs_minecraft_item_stack::PatchEntry;
use mcrs_minecraft_nbt::nbt_tag::deepest;
use mcrs_minecraft_nbt::{MAX_DEPTH, WriteError};
use mcrs_minecraft_nbt_serde::{SerializeError, levels_of};

use crate::nbt_bytes::decode;
use mcrs_minecraft_item_shape::shapes::SHAPES;
use mcrs_minecraft_item_shape::{IdNames, NameIds};
use mcrs_minecraft_item_shape_codec::Saved;
use mcrs_minecraft_item_stack::SavedError;

const SHALLOW_BYTES: usize = 2 * (MAX_DEPTH as usize - 32);

pub(crate) fn nbt_depth(patch: &[PatchEntry]) -> Result<u32, SavedError> {
    let mut components: Option<u32> = None;
    for entry in patch {
        let level = match entry {
            PatchEntry::Value(_) => continue,
            PatchEntry::Removal(_) => deepest([]),
            PatchEntry::Unknown(value) => decode(&value.bytes)
                .map_err(|_| SavedError::TooDeep)?
                .depth(MAX_DEPTH),
        };
        components = Some(components.map_or(level, |deepest| deepest.max(level)));
    }
    Ok(deepest(components.map(|level| level.saturating_add(1))))
}

pub(crate) fn check_saved_depth<L: NameIds + IdNames>(
    patch: &[PatchEntry],
    names: &L,
) -> Result<(), SavedError> {
    let held = nbt_depth(patch)?;
    let mut scratch = Vec::new();
    let deepest = patch
        .iter()
        .filter_map(|entry| match entry {
            PatchEntry::Value(value) if value.bytes().len() >= SHALLOW_BYTES => {
                Saved::new(SHAPES, value.component(), value.bytes(), names)
            }
            _ => None,
        })
        .map(|saved| match levels_of(&saved, &mut scratch) {
            Ok(levels) => levels.saturating_add(2),
            Err(SerializeError::Write(WriteError::TooDeep)) => u32::MAX,
            Err(_) => 2,
        })
        .fold(held, u32::max);
    if deepest > MAX_DEPTH {
        return Err(SavedError::TooDeep);
    }
    Ok(())
}

pub(crate) fn check_nbt_depth(patch: &[PatchEntry]) -> Result<(), SavedError> {
    if nbt_depth(patch)? > MAX_DEPTH {
        return Err(SavedError::TooDeep);
    }
    Ok(())
}
