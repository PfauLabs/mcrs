use mcrs_minecraft_item_component::BuiltinKey;
use mcrs_minecraft_nbt::nbt_tag::NbtTag;
use mcrs_minecraft_nbt_serde::from_tag;
use mcrs_minecraft_text::Text;

use crate::SavedError;

pub(crate) fn read_text(tag: &NbtTag, component: BuiltinKey) -> Result<Text, SavedError> {
    from_tag(tag.clone()).map_err(|_| SavedError::BadValue(component))
}
