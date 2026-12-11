use alloc::vec::Vec;
use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use mcrs_minecraft_dimension_key::dimension_keys::{OVERWORLD, THE_END, THE_NETHER};
use mcrs_minecraft_dimension_key::registry_keys::{Dimension as DimensionKey, DimensionType};
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_resource_id::Id;

#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct RunningDimensions(Vec<RunningDimension>);

#[derive(Clone, Debug, PartialEq)]
pub struct RunningDimension {
    pub label: Entity,
    pub key: ResourceKeyBuf<DimensionKey>,
    pub dimension_type: Id<DimensionType>,
}

impl RunningDimensions {
    pub fn iter(&self) -> impl Iterator<Item = &RunningDimension> {
        self.0.iter()
    }

    pub fn insert(&mut self, dimension: RunningDimension) {
        self.0.push(dimension);
        self.0.sort_by(|a, b| rank(&a.key).cmp(&rank(&b.key)));
    }

    pub fn remove(&mut self, label: Entity) {
        self.0.retain(|dimension| dimension.label != label);
    }
}

fn rank(key: &ResourceKeyBuf<DimensionKey>) -> (u8, &str) {
    let vanilla = [OVERWORLD, THE_NETHER, THE_END]
        .iter()
        .position(|vanilla| *vanilla == *key)
        .unwrap_or(3) as u8;
    (vanilla, key.as_str())
}
