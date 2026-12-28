use crate::column::ColumnIndex;
use crate::column::ColumnSections;
use bevy_derive::Deref;
use bevy_ecs::prelude::{Component, Entity, Query};
use bevy_ecs::system::SystemParam;
use bevy_math::DVec3;
use mcrs_voxel::{ColumnPos, SectionPos};

#[derive(Component, Clone, Copy, Debug)]
#[relationship(relationship_target = SectionEntities)]
pub struct InSection(pub Entity);

#[derive(Component, Debug, Default, Deref)]
#[relationship_target(relationship = InSection)]
pub struct SectionEntities(Vec<Entity>);

#[derive(SystemParam)]
pub struct SectionSearch<'w, 's> {
    dimensions: Query<'w, 's, &'static ColumnIndex>,
    columns: Query<'w, 's, &'static ColumnSections>,
    holding: Query<'w, 's, &'static SectionEntities>,
}

impl SectionSearch<'_, '_> {
    pub fn entities_of_sections_in(&self, low: DVec3, high: DVec3, mut each: impl FnMut(Entity)) {
        let Ok(index) = self.dimensions.single() else {
            return;
        };
        let (low, high) = (SectionPos::from(low), SectionPos::from(high));
        for x in low.x..=high.x {
            for z in low.z..=high.z {
                let Some(column) = index
                    .get(&ColumnPos::new(x, z))
                    .and_then(|slot| self.columns.get(slot.entity).ok())
                else {
                    continue;
                };
                for section in column.loaded_between(low.y, high.y) {
                    if let Ok(held) = self.holding.get(section) {
                        held.iter().copied().for_each(&mut each);
                    }
                }
            }
        }
    }
}
