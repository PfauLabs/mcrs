use std::sync::Arc;

use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use mcrs_minecraft_dimension_key::dimension_keys::{OVERWORLD, THE_END, THE_NETHER};
use mcrs_minecraft_dimension_key::registry_keys::{Dimension as DimensionKey, DimensionType};
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_resource_id::Id;

#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct RunningDimensions(Arc<Vec<RunningDimension>>);

#[derive(Clone, Debug, PartialEq)]
pub struct RunningDimension {
    pub label: Entity,
    pub key: ResourceKeyBuf<DimensionKey>,
    pub dimension_type: Id<DimensionType>,
    pub has_weather: bool,
    pub leads_start_list: bool,
}

impl RunningDimensions {
    pub fn iter(&self) -> impl Iterator<Item = &RunningDimension> {
        self.0.iter()
    }

    #[must_use]
    pub fn find(&self, key: &ResourceKeyBuf<DimensionKey>) -> Option<&RunningDimension> {
        self.iter().find(|dimension| dimension.key == *key)
    }

    #[must_use]
    pub fn world_spawn(
        &self,
        saved: Option<&ResourceKeyBuf<DimensionKey>>,
    ) -> Option<&RunningDimension> {
        let first = self.iter().find(|dimension| dimension.leads_start_list);
        find_world_spawn(saved, first, |key| self.find(key))
    }

    pub fn insert(&mut self, dimension: RunningDimension) {
        let rows = Arc::make_mut(&mut self.0);
        rows.push(dimension);
        rows.sort_by(|a, b| rank(&a.key).cmp(&rank(&b.key)));
    }

    pub fn remove(&mut self, label: Entity) {
        Arc::make_mut(&mut self.0).retain(|dimension| dimension.label != label);
    }
}

pub fn find_world_spawn<T>(
    saved: Option<&ResourceKeyBuf<DimensionKey>>,
    first: Option<T>,
    find: impl Fn(&ResourceKeyBuf<DimensionKey>) -> Option<T>,
) -> Option<T> {
    saved
        .and_then(&find)
        .or_else(|| find(&OVERWORLD.into()))
        .or(first)
}

fn rank(key: &ResourceKeyBuf<DimensionKey>) -> (u8, &str) {
    let vanilla = [OVERWORLD, THE_NETHER, THE_END]
        .iter()
        .position(|vanilla| *vanilla == *key)
        .unwrap_or(3) as u8;
    (vanilla, key.as_str())
}
