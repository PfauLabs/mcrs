use bevy_ecs::entity::Entity;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_resource::ResourceLocation;

#[derive(Clone, Debug)]
pub struct DimensionEntry {
    pub label: Entity,
    pub key: ResourceKeyBuf<Dimension>,
    pub coordinate_scale: f64,
}

#[derive(Debug, Default)]
pub struct DimensionTargets {
    entries: Vec<DimensionEntry>,
}

impl DimensionTargets {
    pub fn iter(&self) -> impl ExactSizeIterator<Item = &DimensionEntry> + Clone {
        self.entries.iter()
    }

    pub fn get(&self, index: usize) -> Option<&DimensionEntry> {
        self.entries.get(index)
    }

    pub fn index_of(&self, label: Entity) -> Option<usize> {
        self.entries.iter().position(|entry| entry.label == label)
    }

    pub fn named(&self, id: ResourceLocation<'_>) -> Option<&DimensionEntry> {
        self.entries
            .iter()
            .find(|entry| entry.key.namespace() == id.namespace() && entry.key.path() == id.path())
    }

    pub fn rebuild(&mut self, entries: impl IntoIterator<Item = DimensionEntry>) {
        self.entries.clear();
        self.entries.extend(entries);
    }
}
