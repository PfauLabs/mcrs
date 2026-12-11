use alloc::boxed::Box;
use alloc::vec::Vec;
use std::io::Cursor;

use mcrs_minecraft_nbt::nbt_read_helper::NbtReadHelper;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt::write_adaptor::WriteAdaptor;

use mcrs_minecraft_item_stack::SavedError;

pub(crate) fn encode(tag: &NbtTag) -> Result<Box<[u8]>, SavedError> {
    let mut writer = WriteAdaptor::new(Vec::new());
    tag.serialize(&mut writer)
        .map_err(|_| SavedError::BadUndecodedBytes)?;
    Ok(writer.into_inner().into_boxed_slice())
}

pub(crate) fn decode(bytes: &[u8]) -> Result<NbtTag, SavedError> {
    let mut reader = NbtReadHelper::new(Cursor::new(bytes));
    let tag = NbtTag::deserialize(&mut reader).map_err(|_| SavedError::BadUndecodedBytes)?;
    let end = reader
        .position()
        .map_err(|_| SavedError::BadUndecodedBytes)?;
    let is_whole = usize::try_from(end).is_ok_and(|end| end == bytes.len());
    if matches!(tag, NbtTag::End) || !is_whole {
        return Err(SavedError::BadUndecodedBytes);
    }
    Ok(tag)
}
