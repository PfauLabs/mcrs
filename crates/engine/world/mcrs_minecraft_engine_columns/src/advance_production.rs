use std::collections::BTreeMap;

use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Component, Local, Query, Res, ResMut};
use mcrs_minecraft_engine_block_update::{BlockChange, BlockPlaced};
use mcrs_minecraft_engine_bus::PlayerView;
use mcrs_minecraft_engine_column_lifecycle::{ColumnCoverage, ColumnLoading, LightGated};
use mcrs_minecraft_engine_dimension::DimensionTypeConfig;
use mcrs_minecraft_engine_section::ColumnIndex;
use mcrs_minecraft_engine_session::{ChunkTrackingView, SentChunkView};
use mcrs_voxel::ColumnPos;

use crate::column_production::{ColumnProduction, Lights, is_loaded};
use crate::column_snapshot::ColumnSnapshots;
use crate::column_store::ColumnStoreLink;
use crate::column_unproduced::ColumnUnproduced;

pub trait HeldColumns: Component {
    fn holds(&self, column: ColumnPos) -> bool;
}

#[derive(Component, Clone, Copy, Debug, Default)]
pub struct NoHeldColumns;

impl HeldColumns for NoHeldColumns {
    fn holds(&self, _column: ColumnPos) -> bool {
        false
    }
}

pub(crate) fn production_has_work(
    production: Res<ColumnProduction>,
    store: Res<ColumnStoreLink>,
    sent_views: Query<&SentChunkView>,
    placed: MessageReader<BlockPlaced>,
    coverage: MessageReader<ColumnCoverage>,
) -> bool {
    let views = sent_views.iter().filter_map(|view| view.0);
    production.has_due_work()
        || !store.is_idle()
        || !placed.is_empty()
        || !coverage.is_empty()
        || !production.views_match(views)
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "the loaded section data moves on to the column store and the light engine"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(3))]
pub(crate) fn advance_production<H: HeldColumns>(
    mut production: ResMut<ColumnProduction>,
    mut store: ResMut<ColumnStoreLink>,
    dims: Query<(
        &ColumnLoading,
        &ColumnIndex,
        &DimensionTypeConfig,
        Option<&H>,
    )>,
    snapshots: ColumnSnapshots,
    sent_views: Query<&SentChunkView>,
    mut placed: MessageReader<BlockPlaced>,
    mut coverage: MessageReader<ColumnCoverage>,
    light_gated: Option<Res<LightGated>>,
    mut unproduced: MessageWriter<ColumnUnproduced>,
    mut pending: Local<Vec<ColumnPos>>,
    mut views: Local<Vec<ChunkTrackingView>>,
) {
    let lights = match light_gated {
        Some(_) => Lights::Yes,
        None => Lights::No,
    };
    let store = &mut *store;
    let dim = dims.iter().next();
    let dim_row = dim.map(|(loading, index, rows, _)| (loading, index, rows));
    let loading = dim.map(|(loading, ..)| loading);
    views.extend(sent_views.iter().filter_map(|view| view.0));
    production.screen(&mut views, dim.map(|(_, _, rows, _)| rows), store);
    let lit_by_data_layer = |column: ColumnPos| {
        dim.is_some_and(|(loading, _, _, streams)| {
            streams.is_some_and(|streams| streams.holds(column)) && !loading.lights(column)
        })
    };
    let changes = placed.read().map(|placed| BlockChange {
        pos: placed.block_pos,
        state: placed.new_state,
    });
    production.note_block_changes(changes, lit_by_data_layer, store, lights);
    for change in coverage.read() {
        if let ColumnCoverage::Entered(column) = *change {
            production.recheck_loaded(column);
        }
    }
    production.take_store_answers(store, lights);
    production.take_snapshots(dim_row, &snapshots, store, lights, &mut pending);
    production.take_light(loading, store);
    production.move_wanted(loading, store, lights, &mut pending);
    unproduced.write_batch(production.take_dropped().map(ColumnUnproduced));
    let production = &*production;
    store.release_written(|column| is_loaded(loading, column) || production.holds(column));
}

#[derive(Debug, Default)]
pub struct ForeignViews(BTreeMap<u64, ChunkTrackingView>);

impl ForeignViews {
    pub fn apply(&mut self, view: PlayerView) -> bool {
        match view.view {
            Some(tracked) => self.0.insert(view.session.0, tracked) != Some(tracked),
            None => self.0.remove(&view.session.0).is_some(),
        }
    }

    pub fn views(&self) -> impl Iterator<Item = ChunkTrackingView> + '_ {
        self.0.values().copied()
    }
}

#[cfg(test)]
mod tests {
    use bevy_ecs::entity::Entity;
    use bevy_ecs::message::MessageRegistry;
    use bevy_ecs::system::RunSystemOnce;
    use bevy_ecs::world::{Mut, World};
    use mcrs_engine_store::{StoreOutput, VersionedChunk};
    use mcrs_minecraft_engine_block_update::BlockPlaced;
    use mcrs_minecraft_engine_dimension::Dimension;
    use mcrs_minecraft_engine_section::{SectionIndex, SectionStageChanged};
    use mcrs_voxel::SectionPos;

    use super::*;
    use crate::column_generation::{GenerationAnswer, GenerationOutcome};
    use crate::column_store::ColumnStoreOutput;
    use crate::heightmap::PendingColumnHeightmaps;
    use crate::stored_columns_landing::tests::empty_column;
    use crate::stored_columns_landing::{LandingPace, PendingColumnFacts, land_stored_columns};

    fn store_world() -> World {
        let mut world = World::new();
        MessageRegistry::register_message::<BlockPlaced>(&mut world);
        MessageRegistry::register_message::<ColumnCoverage>(&mut world);
        MessageRegistry::register_message::<ColumnUnproduced>(&mut world);
        MessageRegistry::register_message::<SectionStageChanged>(&mut world);
        world.init_resource::<PendingColumnHeightmaps>();
        world.init_resource::<PendingColumnFacts>();
        world
    }

    fn found(column: ColumnPos) -> ColumnStoreOutput {
        StoreOutput::Found {
            key: column,
            chunk: empty_chunk(),
        }
    }

    fn viewed_world(store: ColumnStoreLink, production: ColumnProduction) -> (World, Entity) {
        let mut world = store_world();
        world.insert_resource(LightGated);
        world.spawn((Dimension, SectionIndex::new()));
        let view = ChunkTrackingView::new(SectionPos::new(0, 0, 0), 4, 4);
        let viewer = world.spawn(SentChunkView(Some(view))).id();
        world.insert_resource(production);
        world.insert_resource(store);
        world
            .run_system_once(advance_production::<NoHeldColumns>)
            .unwrap();
        (world, viewer)
    }

    #[test]
    fn a_world_forgets_the_writes_of_columns_that_nothing_uses() {
        let held = ColumnPos::new(0, 0);
        let left: Vec<ColumnPos> = (1..=8).map(|x| ColumnPos::new(x, -x)).collect();
        for generates in [true, false] {
            let mut store = ColumnStoreLink::default();
            if generates {
                store.generate_through_world();
            }
            store.take(held, Entity::PLACEHOLDER);
            for &column in left.iter().chain([&held]) {
                store.put(column, empty_column());
            }
            let mut world = World::new();
            MessageRegistry::register_message::<BlockPlaced>(&mut world);
            MessageRegistry::register_message::<ColumnUnproduced>(&mut world);
            MessageRegistry::register_message::<SectionStageChanged>(&mut world);
            world.init_resource::<PendingColumnHeightmaps>();
            world.init_resource::<PendingColumnFacts>();
            world.init_resource::<LandingPace>();
            world.spawn((Dimension, SectionIndex::new()));
            world.insert_resource(ColumnProduction::default());
            world.insert_resource(store);
            world
                .run_system_once(advance_production::<NoHeldColumns>)
                .unwrap();

            let store = world.resource::<ColumnStoreLink>();
            assert!(
                store.last_written(held).is_some(),
                "a column with a read keeps its write"
            );
            for &column in &left {
                assert!(
                    store.last_written(column).is_none(),
                    "the disk has the column, generates {generates}"
                );
            }

            let mut store = world.resource_mut::<ColumnStoreLink>();
            let Some(version) = store.last_written(held) else {
                panic!("the held column keeps its write");
            };
            store.receive(vec![
                StoreOutput::Missing { key: held },
                StoreOutput::Found {
                    key: held,
                    chunk: VersionedChunk {
                        version,
                        chunk: empty_column(),
                    },
                },
            ]);
            world.run_system_once(land_stored_columns).unwrap();
            world
                .run_system_once(advance_production::<NoHeldColumns>)
                .unwrap();
            assert!(
                world
                    .resource::<ColumnStoreLink>()
                    .last_written(held)
                    .is_none(),
                "a write is forgotten once its read lands, generates {generates}"
            );
        }
    }

    fn step(world: &mut World, stored: Vec<ColumnStoreOutput>, generated: Vec<GenerationAnswer>) {
        let mut store = world.resource_mut::<ColumnStoreLink>();
        store.receive(stored);
        store.receive_generated(generated);
        world.run_system_once(land_stored_columns).unwrap();
        world
            .run_system_once(advance_production::<NoHeldColumns>)
            .unwrap();
    }

    #[test]
    fn a_column_that_waits_for_a_failed_neighbour_does_not_fetch_it_again() {
        let waiting = ColumnPos::new(0, 0);
        let failed = ColumnPos::new(1, 0);
        let mut store = ColumnStoreLink::default();
        store.generate_through_world();
        let mut production = ColumnProduction::default();
        production.want(waiting, &store);
        let mut world = World::new();
        MessageRegistry::register_message::<BlockPlaced>(&mut world);
        MessageRegistry::register_message::<ColumnUnproduced>(&mut world);
        MessageRegistry::register_message::<SectionStageChanged>(&mut world);
        world.init_resource::<PendingColumnHeightmaps>();
        world.init_resource::<PendingColumnFacts>();
        world.init_resource::<LandingPace>();
        world.insert_resource(LightGated);
        world.spawn((Dimension, SectionIndex::new()));
        world.spawn(SentChunkView(Some(ChunkTrackingView::new(
            SectionPos::new(0, 0, 0),
            4,
            4,
        ))));
        world.insert_resource(production);
        world.insert_resource(store);
        world
            .run_system_once(advance_production::<NoHeldColumns>)
            .unwrap();
        let answers = [
            (vec![StoreOutput::Missing { key: waiting }], vec![]),
            (
                "the column arrives first",
                vec![waiting],
                [generated.clone(), refused.clone()],
            ),
            (
                "the neighbour fails first",
                vec![failed, waiting],
                [refused, generated],
            ),
        ] {
            let mut store = ColumnStoreLink::default();
            store.generate_through_world();
            let mut production = ColumnProduction::default();
            for column in wanted {
                production.want(column, &store);
            }
            let (mut world, _) = viewed_world(store, production);
            for (column, outcome) in answers {
                step(
                    &mut world,
                    vec![StoreOutput::Missing { key: column }],
                    vec![],
                );
                step(
                    &mut world,
                    vec![],
                    vec![GenerationAnswer { column, outcome }],
                );
            }

            assert!(
                !world
                    .resource::<ColumnStoreLink>()
                    .reads
                    .contains_key(&failed),
                "{order}: a neighbour whose generation failed is not fetched again for the same ask"
            );
            assert!(
                world.resource::<ColumnProduction>().wants(waiting),
                "{order}: the column waits for the failed neighbour"
            );
            let others = waiting.square(1).filter(|&column| column != failed);
            step(&mut world, others.map(found).collect(), vec![]);
            assert!(
                !world.resource::<ColumnProduction>().has_due_work(),
                "{order}: a column that waits is no work for a tick"
            );

            world.resource_scope(|world, mut production: Mut<ColumnProduction>| {
                production.want(failed, world.resource::<ColumnStoreLink>());
            });
            world
                .run_system_once(advance_production::<NoHeldColumns>)
                .unwrap();
            step(&mut world, waiting.square(1).map(found).collect(), vec![]);
            assert!(
                world
                    .resource_mut::<ColumnProduction>()
                    .take_light_awaits()
                    .any(|column| column == waiting),
                "{order}: the column goes on when a new ask brings its neighbour"
            );
        }
    }

    #[test]
    fn a_written_column_that_waits_for_a_failed_neighbour_keeps_its_write_until_no_view_has_it() {
        let waiting = ColumnPos::new(0, 0);
        let failed = ColumnPos::new(1, 0);
        let mut store = ColumnStoreLink::default();
        store.generate_through_world();
        store.put(waiting, empty_column());
        let mut production = ColumnProduction::default();
        production.want(waiting, &store);
        let mut world = World::new();
        MessageRegistry::register_message::<BlockPlaced>(&mut world);
        MessageRegistry::register_message::<ColumnUnproduced>(&mut world);
        MessageRegistry::register_message::<SectionStageChanged>(&mut world);
        world.init_resource::<PendingColumnHeightmaps>();
        world.init_resource::<PendingColumnFacts>();
        world.init_resource::<LandingPace>();
        world.insert_resource(LightGated);
        world.spawn((Dimension, SectionIndex::new()));
        world.spawn(SentChunkView(Some(ChunkTrackingView::new(
            SectionPos::new(0, 0, 0),
            4,
            4,
        ))));
        world.insert_resource(production);
        world.insert_resource(store);
        world
            .run_system_once(advance_production::<NoHeldColumns>)
            .unwrap();
        let Some(version) = world.resource::<ColumnStoreLink>().last_written(waiting) else {
            panic!("a wanted column keeps its write");
        };
        let answers = [
            (
                vec![StoreOutput::Found {
                    key: waiting,
                    chunk: VersionedChunk {
                        version,
                        chunk: empty_column(),
                    },
                }],
                vec![],
            ),
            (vec![StoreOutput::Missing { key: failed }], vec![]),
            (
                vec![],
                vec![GenerationAnswer {
                    column: failed,
                    outcome: GenerationOutcome::Failed,
                }],
            ),
        ];
        for (stored, generated) in answers {
            step(&mut world, stored, generated);
        }

        assert_eq!(
            world.resource::<ColumnStoreLink>().last_written(waiting),
            Some(version),
            "the column that waits keeps its write"
        );
        world.despawn(viewer);
        world
            .run_system_once(advance_production::<NoHeldColumns>)
            .unwrap();
        assert!(!world.resource::<ColumnProduction>().wants(waiting));
        assert!(
            world
                .resource::<ColumnStoreLink>()
                .last_written(waiting)
                .is_none(),
            "a column that no view has keeps no write"
        );
    }

    #[test]
    fn a_viewed_column_that_the_generator_abandoned_is_read_again() {
        let column = ColumnPos::new(0, 0);
        let mut store = ColumnStoreLink::default();
        store.generate_through_world();
        let mut production = ColumnProduction::default();
        production.want(column, &store);
        let (mut world, _) = viewed_world(store, production);
        step(
            &mut world,
            vec![StoreOutput::Missing { key: column }],
            vec![],
        );
        step(
            &mut world,
            vec![],
            vec![GenerationAnswer {
                column,
                outcome: GenerationOutcome::Abandoned,
            }],
        );

        assert!(world.resource::<ColumnProduction>().wants(column));
        assert!(
            world
                .resource::<ColumnStoreLink>()
                .reads
                .contains_key(&column)
        );
    }

    #[test]
    fn a_refused_column_in_the_loaded_area_leaves_no_production_work() {
        let column = ColumnPos::new(0, 0);
        let mut world = store_world();
        let loading = ColumnLoading::bounded(0..=0).with_tickets([column]);
        world.spawn((
            loading,
            ColumnIndex::default(),
            DimensionTypeConfig::new(0, 16),
        ));
        let store = ColumnStoreLink::default();
        let mut production = ColumnProduction::default();
        production.want(column, &store);
        world.insert_resource(store);
        world.insert_resource(production);
        world
            .run_system_once(advance_production::<NoHeldColumns>)
            .unwrap();
        assert!(
            !world.resource::<ColumnProduction>().is_idle(),
            "a loaded column waits for its sections"
        );

        world
            .resource_mut::<ColumnStoreLink>()
            .refuse(column, vec![Entity::PLACEHOLDER]);
        world
            .run_system_once(advance_production::<NoHeldColumns>)
            .unwrap();
        assert!(
            world.resource::<ColumnProduction>().is_idle(),
            "a column whose generation failed leaves no production work"
        );
    }
}
