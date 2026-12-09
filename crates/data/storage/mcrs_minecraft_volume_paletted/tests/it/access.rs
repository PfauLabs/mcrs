use mcrs_minecraft_volume::{Cursor, Denied, Unavailable};
use mcrs_minecraft_volume_paletted::SparseVolume;
use mcrs_voxel::BlockStateId;

#[test]
fn per_call_types_stay_small() {
    assert!(size_of::<Result<BlockStateId, Unavailable>>() <= 4);
    assert!(size_of::<Result<BlockStateId, Denied>>() <= 4);
    assert!(size_of::<Cursor<'_, SparseVolume>>() <= 48);
}
