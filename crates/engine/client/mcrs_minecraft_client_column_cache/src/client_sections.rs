use bevy::app::{App, FixedUpdate, Plugin};
use bevy::ecs::change_detection::DetectChangesMut;
use bevy::ecs::prelude::{
    Commands, Entity, IntoScheduleConfigs, MessageReader, MessageWriter, Single,
};
use bevy::ecs::schedule::common_conditions::on_message;
use mcrs_minecraft_engine_dimension::{DimensionTypeConfig, InDimension};
use mcrs_minecraft_engine_section::{
    ColumnIndex, ColumnLifecycleSet, ColumnPlugin, SectionBundle, SectionIndex,
    SectionMembershipSet, SectionStage, SectionStageChanged,
};
use mcrs_minecraft_engine_world::SectionMembershipPlugin;
use mcrs_voxel::SectionPos;

use crate::column_change::ColumnChange;

pub struct ClientSectionsPlugin;

impl Plugin for ClientSectionsPlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((ColumnPlugin, SectionMembershipPlugin));
        app.add_message::<ColumnChange>();
        app.world_mut().spawn((
            ColumnIndex::default(),
            SectionIndex::new(),
            DimensionTypeConfig::new(0, 0),
        ));
        app.add_systems(
            FixedUpdate,
            follow_column_changes
                .run_if(on_message::<ColumnChange>)
                .before(SectionMembershipSet::AfterPlayerMoves)
                .before(SectionMembershipSet::AfterPass)
                .before(ColumnLifecycleSet),
        );
    }
}

fn follow_column_changes(
    mut changes: MessageReader<ColumnChange>,
    dimension: Single<(Entity, &mut SectionIndex, &mut DimensionTypeConfig)>,
    mut stages: MessageWriter<SectionStageChanged>,
    mut commands: Commands,
) {
    let (dim, mut index, mut config) = dimension.into_inner();
    for change in changes.read() {
        match change {
            ColumnChange::Arrived(column_pos, column) => {
                let mut ys = column.sections().map(|(y, _)| y);
                let Some(lowest) = ys.next() else {
                    continue;
                };
                let count = 1 + ys.count() as u32;
                config.set_if_neq(DimensionTypeConfig::new(
                    lowest * SectionPos::SIZE as i32,
                    count * SectionPos::SIZE as u32,
                ));
                for (y, _) in column.sections() {
                    let pos = SectionPos::new(column_pos.x, y, column_pos.z);
                    let section = commands
                        .spawn(SectionBundle::new(InDimension(dim), pos))
                        .insert(SectionStage::Loaded)
                        .id();
                    index.insert(pos, section);
                    stages.write(SectionStageChanged::spawned(
                        section,
                        pos,
                        dim,
                        SectionStage::Loaded,
                    ));
                }
            }
            ColumnChange::Departed(column_pos, column) => {
                for (y, _) in column.sections() {
                    let pos = SectionPos::new(column_pos.x, y, column_pos.z);
                    let Some(section) = index.remove(pos, None) else {
                        continue;
                    };
                    commands.entity(section).despawn();
                    stages.write(SectionStageChanged {
                        section,
                        pos,
                        dim,
                        from: Some(SectionStage::Loaded),
                        to: SectionStage::Unloading,
                    });
                }
            }
            ColumnChange::Rebiomed(_)
            | ColumnChange::Relit(..)
            | ColumnChange::Filled(_)
            | ColumnChange::Reblocked(..)
            | ColumnChange::Signed(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::column_fixtures::{air_column_section, drained};
    use crate::column_store::ColumnStore;
    use bevy::ecs::prelude::{Insert, On, Query, With, World};
    use bevy::math::DVec3;
    use mcrs_minecraft_client_column::Column;
    use mcrs_minecraft_engine_section::{ColumnSections, InSection, SectionLookup};
    use mcrs_minecraft_motion_state::Transform;
    use mcrs_minecraft_volume::ColumnLayout;
    use mcrs_voxel::ColumnPos;

    #[derive(Debug, PartialEq)]
    struct Held {
        columns: Vec<(ColumnPos, Vec<i32>)>,
        sections: usize,
        config: DimensionTypeConfig,
        stander: Option<SectionPos>,
    }

    fn held(world: &mut World, stander: Entity) -> Held {
        let (index, sections, config) = world
            .query::<(&ColumnIndex, &SectionIndex, &DimensionTypeConfig)>()
            .single(world)
            .expect("one dimension");
        let mut columns: Vec<(ColumnPos, Vec<i32>)> = index
            .iter()
            .map(|(&pos, slot)| {
                let held = world
                    .get::<ColumnSections>(slot.entity)
                    .expect("an indexed column has its sections");
                let ys = held
                    .iter()
                    .zip(held.min_section_y..)
                    .filter(|(slot, y)| match slot {
                        SectionLookup::Loaded(section) => {
                            sections.get(SectionPos::new(pos.x, *y, pos.z)) == Some(*section)
                        }
                        SectionLookup::Unloaded | SectionLookup::OutOfRange => false,
                    })
                    .map(|(_, y)| y)
                    .collect();
                (pos, ys)
            })
            .collect();
        columns.sort_by_key(|(pos, _)| *pos);
        let sections = ColumnPos::new(0, 0)
            .square(2)
            .flat_map(|pos| (-4..=4).map(move |y| SectionPos::new(pos.x, y, pos.z)))
            .filter(|&pos| sections.get(pos).is_some())
            .count();
        let config = *config;
        let stander = world
            .get::<InSection>(stander)
            .and_then(|&InSection(section)| world.get::<SectionPos>(section))
            .copied();
        Held {
            columns,
            sections,
            config,
            stander,
        }
    }

    fn column(min_section_y: i32, count: usize) -> Column {
        Column::unlit(
            min_section_y,
            (0..count).map(|_| air_column_section(0)).collect(),
        )
    }

    fn assert_the_section_is_there(
        link: On<Insert<InSection>>,
        links: Query<&InSection>,
        sections: Query<(), With<SectionStage>>,
    ) {
        let &InSection(section) = links.get(link.entity).expect("the link was inserted");
        assert!(sections.contains(section), "a link to a section that left");
    }

    #[test]
    fn an_entity_that_moves_as_the_dimension_changes_links_to_no_section_that_leaves() {
        let mut app = App::new();
        app.add_plugins(ClientSectionsPlugin)
            .add_observer(assert_the_section_is_there);
        let mover = app
            .world_mut()
            .spawn(Transform::from_translation(DVec3::new(1.0, 1.0, 1.0)))
            .id();
        let mut store = ColumnStore::default();
        let tick = |app: &mut App, store: &mut ColumnStore| {
            for change in drained(store) {
                app.world_mut().write_message(change);
            }
            app.world_mut().run_schedule(FixedUpdate);
        };
        store.enter(ColumnLayout::new(0, 1).expect("a column extent"));
        store.insert(ColumnPos::new(0, 0), column(0, 1));
        store.insert(ColumnPos::new(1, 0), column(0, 1));
        tick(&mut app, &mut store);
        store.enter(ColumnLayout::new(0, 2).expect("a column extent"));
        app.world_mut()
            .get_mut::<Transform>(mover)
            .expect("the mover has a place")
            .translation
            .x = 17.0;
        tick(&mut app, &mut store);
        assert_eq!(held(app.world_mut(), mover).stander, None);
    }

    #[test]
    fn the_sections_of_the_client_follow_the_column_store() {
        type Step = fn(&mut ColumnStore);
        let (near, far) = (ColumnPos::new(0, 0), ColumnPos::new(1, 0));
        let cases: [(&str, Step, Held); 4] = [
            (
                "arrive",
                |store| {
                    store.enter(ColumnLayout::new(-1, 2).expect("a column extent"));
                    store.insert(ColumnPos::new(0, 0), column(-1, 2));
                    store.insert(ColumnPos::new(1, 0), column(-1, 2));
                },
                Held {
                    columns: vec![(near, vec![-1, 0]), (far, vec![-1, 0])],
                    sections: 4,
                    config: DimensionTypeConfig::new(-16, 32),
                    stander: Some(SectionPos::new(0, 0, 0)),
                },
            ),
            (
                "replace",
                |store| store.insert(ColumnPos::new(0, 0), column(-1, 2)),
                Held {
                    columns: vec![(near, vec![-1, 0]), (far, vec![-1, 0])],
                    sections: 4,
                    config: DimensionTypeConfig::new(-16, 32),
                    stander: Some(SectionPos::new(0, 0, 0)),
                },
            ),
            (
                "depart",
                |store| store.remove(ColumnPos::new(0, 0)),
                Held {
                    columns: vec![(far, vec![-1, 0])],
                    sections: 2,
                    config: DimensionTypeConfig::new(-16, 32),
                    stander: None,
                },
            ),
            (
                "dimension change",
                |store| {
                    store.enter(ColumnLayout::new(0, 3).expect("a column extent"));
                    store.insert(ColumnPos::new(0, 0), column(0, 3));
                },
                Held {
                    columns: vec![(near, vec![0, 1, 2])],
                    sections: 3,
                    config: DimensionTypeConfig::new(0, 48),
                    stander: Some(SectionPos::new(0, 0, 0)),
                },
            ),
        ];

        let mut app = App::new();
        app.add_plugins(ClientSectionsPlugin);
        let stander = app
            .world_mut()
            .spawn(Transform::from_translation(DVec3::new(1.0, 1.0, 1.0)))
            .id();
        let mut store = ColumnStore::default();
        for (name, step, expected) in cases {
            step(&mut store);
            for change in drained(&mut store) {
                app.world_mut().write_message(change);
            }
            app.world_mut().run_schedule(FixedUpdate);
            assert_eq!(held(app.world_mut(), stander), expected, "{name}");
        }
        let live = app
            .world_mut()
            .query::<&SectionStage>()
            .iter(app.world())
            .count();
        assert_eq!(live, 3, "a section that left is gone");
    }
}
