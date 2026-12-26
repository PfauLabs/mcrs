use std::sync::Arc;

use bevy_ecs::resource::Resource;
use mcrs_minecraft_dimension_key::dimension_keys::OVERWORLD;
use mcrs_minecraft_dimension_key::registry_keys::{Dimension, DimensionType};
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_resource_id::Id;

#[derive(Resource, Clone, Debug)]
pub struct DimensionList {
    keys: Arc<[ResourceKeyBuf<Dimension>]>,
    types: Vec<Id<DimensionType>>,
}

impl DimensionList {
    pub fn new(
        list: impl IntoIterator<Item = (ResourceKeyBuf<Dimension>, Id<DimensionType>)>,
    ) -> Self {
        let (keys, types): (Vec<_>, Vec<_>) = list.into_iter().unzip();
        DimensionList {
            keys: keys.into(),
            types,
        }
    }

    #[must_use]
    pub fn keys(&self) -> &Arc<[ResourceKeyBuf<Dimension>]> {
        &self.keys
    }

    #[must_use]
    pub fn index_of(&self, key: &ResourceKeyBuf<Dimension>) -> Option<usize> {
        self.keys.iter().position(|candidate| candidate == key)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&ResourceKeyBuf<Dimension>, Id<DimensionType>)> {
        self.keys.iter().zip(self.types.iter().copied())
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.keys.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }
}

pub fn find_world_spawn<T>(
    saved: Option<&ResourceKeyBuf<Dimension>>,
    listed: Option<&DimensionList>,
    find: impl Fn(&ResourceKeyBuf<Dimension>) -> Option<T>,
) -> Option<T> {
    saved
        .and_then(&find)
        .or_else(|| find(&OVERWORLD.into()))
        .or_else(|| find(listed?.keys.first()?))
}
