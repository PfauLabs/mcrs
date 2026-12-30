use mcrs_minecraft_anvil::{BlendingData, ChunkStructures, RetroGen, UpgradeData};
use mcrs_minecraft_block_entity::SavedBlockEntity;

#[derive(Clone, Debug, Default, bevy_ecs::component::Component)]
pub struct RawBlockEntities(pub Vec<SavedBlockEntity>);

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
    pub unplaced_block_entities: Vec<SavedBlockEntity>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, bevy_ecs::component::Component)]
pub(crate) enum SavedLight {
    Kept { is_light_on: bool },
    Stale,
}
