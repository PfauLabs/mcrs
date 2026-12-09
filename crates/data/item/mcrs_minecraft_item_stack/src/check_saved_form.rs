use mcrs_minecraft_item_component::PatchEntry;

use crate::WireError;
use crate::fault::Fault;
use crate::nbt_depth::check_nbt_depth;
use mcrs_minecraft_item_shape::NameLookup;

pub(crate) fn check_saved_form<L: NameLookup>(
    patch: &[PatchEntry],
    names: &L,
) -> Result<(), WireError> {
    check_nbt_depth(patch, names).map_err(Fault::into_wire)
}
