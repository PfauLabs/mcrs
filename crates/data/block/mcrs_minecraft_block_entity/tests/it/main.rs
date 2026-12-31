mod client_data;
mod typed_block_entity;

use mcrs_minecraft_block_entity::{JigsawFront, Loaded, SavedBlockEntity};
use mcrs_minecraft_block_key::block_entity_type_keys::BlockEntityType;
use mcrs_minecraft_nbt::NbtCompound;
use mcrs_voxel::ColumnPos;

fn read_in_own_block(compound: NbtCompound) -> Loaded {
    let kind = compound
        .get_str("id")
        .and_then(|id| BlockEntityType::read(&id));
    SavedBlockEntity::read_in_column(compound, ColumnPos::new(0, 0), |_| {
        kind.map(|kind| (kind, JigsawFront::default()))
    })
    .loaded
}

#[global_allocator]
static GLOBAL: mcrs_test_alloc::CountingAllocator = mcrs_test_alloc::CountingAllocator;
