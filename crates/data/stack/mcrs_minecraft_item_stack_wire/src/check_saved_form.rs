use mcrs_minecraft_item_stack::PatchEntry;

use crate::WireError;

use mcrs_minecraft_item_stack_saved::check_nbt_depth;

pub(crate) fn check_saved_form(patch: &[PatchEntry]) -> Result<(), WireError> {
    check_nbt_depth(patch).map_err(|_| WireError::TooDeep)
}
