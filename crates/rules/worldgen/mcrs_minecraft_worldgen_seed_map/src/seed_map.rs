use crate::structure_index::StructureIndex;
use std::sync::Arc;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub struct SeedMap {
    index: Arc<StructureIndex>,
}

impl SeedMap {
    #[must_use]
    pub fn new(index: Arc<StructureIndex>) -> SeedMap {
        SeedMap { index }
    }

    #[must_use]
    pub fn index(&self) -> &StructureIndex {
        &self.index
    }

    #[must_use]
    pub fn shared(&self) -> Arc<StructureIndex> {
        Arc::clone(&self.index)
    }
}
