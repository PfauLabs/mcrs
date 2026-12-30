use bevy_derive::{Deref, DerefMut};
use bevy_ecs::prelude::{Component, ContainsEntity, Entity};
use mcrs_minecraft_dimension_environment::dimension_type::DimensionTypeFile;
use mcrs_minecraft_dimension_key::registry_keys::DimensionType;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_volume::ColumnLayout;
use mcrs_voxel::SectionPos;

#[derive(Component, Default)]
pub struct Dimension;

#[derive(Component)]
#[component(storage = "SparseSet")]
pub struct HasSkyLight;

#[derive(Component)]
#[component(storage = "SparseSet")]
pub struct HasWeather;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct DimensionTypeId(pub Id<DimensionType>);

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub struct SeaLevel(pub i32);

#[derive(Component, Clone, Debug, Copy, PartialEq, Eq, DerefMut, Deref)]
pub struct InDimension(pub Entity);

impl ContainsEntity for InDimension {
    fn entity(&self) -> Entity {
        self.0
    }
}

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchTop {
    Heightmap,
    Height(i32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Component)]
pub struct DimensionTypeConfig {
    pub min_y: i32,
    pub height: u32,
    pub section_count: u32,
}

impl DimensionTypeConfig {
    pub fn new(min_y: i32, height: u32) -> Self {
        Self {
            min_y,
            height,
            section_count: height >> SectionPos::BITS,
        }
    }

    pub fn of(file: &DimensionTypeFile) -> Self {
        Self::new(file.min_y, file.height)
    }

    #[must_use]
    pub fn layout(&self) -> Option<ColumnLayout> {
        ColumnLayout::new(self.min_y >> SectionPos::BITS, self.section_count)
    }

    pub fn max_y(&self) -> i32 {
        self.min_y + self.height as i32 - 1
    }
}
