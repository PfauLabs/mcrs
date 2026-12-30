use crate::column::ColumnIndex;
use crate::column::ColumnSections;
use crate::column::ColumnSlot;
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
        let mut visit = |slot: &ColumnSlot| {
            let Ok(column) = self.columns.get(slot.entity) else {
                return;
            };
            for section in column.loaded_between(low.y, high.y) {
                if let Ok(held) = self.holding.get(section) {
                    held.iter().copied().for_each(&mut each);
                }
            }
        };
        let span =
            |low: i32, high: i32| u64::try_from(i64::from(high) - i64::from(low) + 1).unwrap_or(0);
        if span(low.x, high.x).saturating_mul(span(low.z, high.z)) <= index.len().max(64) as u64 {
            for x in low.x..=high.x {
                for z in low.z..=high.z {
                    if let Some(slot) = index.get(&ColumnPos::new(x, z)) {
                        visit(slot);
                    }
                }
            }
        } else {
            let mut held: Vec<_> = index
                .iter()
                .filter(|(at, _)| {
                    (low.x..=high.x).contains(&at.x) && (low.z..=high.z).contains(&at.z)
                })
                .collect();
            held.sort_unstable_by_key(|(at, _)| (at.x, at.z));
            held.into_iter().for_each(|(_, slot)| visit(slot));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_ecs::prelude::World;
    use bevy_ecs::system::RunSystemOnce;

    #[test]
    fn a_range_gives_the_entities_of_its_columns_in_the_order_of_x_then_z() {
        let mut world = World::new();
        let mut index = ColumnIndex::default();
        let held = [2, 0, 1].map(|x| {
            let section = world.spawn_empty().id();
            let entity = world.spawn(InSection(section)).id();
            let mut sections = ColumnSections::new(0, 1);
            sections.set_loaded(0, section);
            let column = world.spawn(sections).id();
            index.insert(ColumnPos::new(x, 0), ColumnSlot { entity: column });
            entity
        });
        world.spawn(index);
        let [last, first, middle] = held;
        let far = 30_000_000.0;
        for (low, high) in [
            (DVec3::ZERO, DVec3::new(47.0, 15.0, 15.0)),
            (DVec3::splat(-far), DVec3::splat(far)),
            (DVec3::NEG_INFINITY, DVec3::INFINITY),
        ] {
            let found = world
                .run_system_once(move |search: SectionSearch| {
                    let mut found = Vec::new();
                    search.entities_of_sections_in(low, high, |entity| found.push(entity));
                    found
                })
                .unwrap();
            assert_eq!(found, [first, middle, last], "{low} to {high}");
        }
    }
}
