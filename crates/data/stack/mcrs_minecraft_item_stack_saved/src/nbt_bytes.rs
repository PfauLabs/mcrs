use alloc::boxed::Box;
use alloc::vec::Vec;

use mcrs_minecraft_nbt::NbtTag;
use mcrs_minecraft_nbt::TagRef;
use mcrs_minecraft_nbt::{Budget, NetworkTag};

use mcrs_minecraft_item_stack::SavedError;

pub(crate) fn encode(tag: TagRef<'_>) -> Result<Box<[u8]>, SavedError> {
    let mut bytes = Vec::new();
    tag.write(&mut bytes)
        .map_err(|_| SavedError::BadUndecodedBytes)?;
    Ok(bytes.into_boxed_slice())
}

pub(crate) fn decode(mut bytes: &[u8]) -> Result<NbtTag, SavedError> {
    let tag = NetworkTag::read(&mut bytes, &mut Budget::unlimited())
        .map_err(|_| SavedError::BadUndecodedBytes)?;
    if !bytes.is_empty() {
        return Err(SavedError::BadUndecodedBytes);
    }
    tag.tag()
        .to_tag()
        .map_err(|_| SavedError::BadUndecodedBytes)
}
