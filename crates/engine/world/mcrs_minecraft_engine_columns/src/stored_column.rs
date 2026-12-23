use mcrs_minecraft_anvil::{BlendingData, ChunkStructures, RetroGen, UpgradeData};
use mcrs_minecraft_nbt::nbt_tag::NbtCompound;

#[derive(Clone, Debug, Default, bevy_ecs::component::Component)]
pub struct RawBlockEntities(pub Vec<NbtCompound>);

#[derive(Clone, Debug, PartialEq, Eq, bevy_ecs::component::Component)]
#[component(immutable)]
pub struct CustomBlockEntity {
    pub id: String,
    pub data: NbtCompound,
}

#[derive(Clone, Copy, Debug, Default, bevy_ecs::component::Component)]
#[component(storage = "SparseSet")]
pub(crate) struct LandedCustomBlockEntity;

#[derive(Clone, Debug, Default, bevy_ecs::component::Component)]
pub struct ColumnStructures(pub ChunkStructures);

#[derive(Clone, Debug, Default, bevy_ecs::component::Component)]
pub struct ColumnRecord {
    pub inhabited_time: i64,
    pub last_update: i64,
    pub retrogen: Option<RetroGen>,
    pub post_processing: Vec<Vec<i16>>,
    pub upgrade_data: UpgradeData,
    pub blending_data: Option<BlendingData>,
}
