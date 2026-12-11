use crate::PatchEntry;

use crate::WireError;

use crate::nbt_depth::check_nbt_depth;

pub(crate) fn check_saved_form(patch: &[PatchEntry]) -> Result<(), WireError> {
    check_nbt_depth(patch).map_err(|_| WireError::TooDeep)
}
