use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::event::{EntityEvent, EventPattern};
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{Commands, Has, Local, On, Query, Res, ResMut, Single};
use bevy_ecs::resource::Resource;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_engine_block_update::BlockPlaced;
use mcrs_minecraft_engine_column_lifecycle::{ColumnCoverage, ColumnLoading};
use mcrs_minecraft_engine_section::{
    BlockEntityInSection, ColumnIndex, ColumnSections, SectionLookup, SectionStage,
};
use mcrs_voxel::ColumnPos;

use crate::column_snapshot::{ColumnSnapshots, section_rows};
use crate::column_store::ColumnStoreLink;
use crate::scheduled_ticks::{HandedTicks, ScheduledTicks};
use crate::section_edits::SectionEdits;
use crate::stored_column::{RawBlockEntities, SavedLight};
use crate::stored_columns_landing::TakenFromStore;
use mcrs_minecraft_anvil::StoredColumn;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_random_tick::GameTick;

#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveRequest {
    Dirty,
    All,
    Last,
}

impl SaveRequest {
    #[must_use]
    pub fn writes_all(self) -> bool {
        matches!(self, Self::All | Self::Last)
    }
}

pub(crate) fn mark_changed_sections(
    mut placed: MessageReader<BlockPlaced>,
    mut sections: Query<(&mut SectionEdits, Option<&mut SavedLight>)>,
) {
    for placed in placed.read() {
        if let Ok((mut edits, light)) = sections.get_mut(placed.chunk) {
            edits.set_if_neq(SectionEdits::Unsaved);
            if let Some(mut light) = light {
                light.set_if_neq(SavedLight::Stale);
            }
        }
    }
}

pub(crate) fn drop_replaced_kept_entries(
    mut placed: MessageReader<BlockPlaced>,
    blocks: Res<Blocks>,
    mut sections: Query<&mut RawBlockEntities>,
) {
    for placed in placed.read() {
        if !blocks.replaces_block(placed.old_state, placed.new_state) {
            continue;
        }
        let at = Some(placed.block_pos);
        if let Ok(mut kept) = sections.get_mut(placed.chunk)
            && kept.0.iter().any(|entry| entry.position() == at)
        {
            kept.0.retain(|entry| entry.position() != at);
        }
    }
}

pub(crate) fn mark_block_entity<E: EventPattern<Event: EntityEvent>>(
    changed: On<E>,
    links: Query<&BlockEntityInSection>,
    mut edits: Query<&mut SectionEdits>,
) {
    if let Ok(&BlockEntityInSection(section)) = links.get(changed.event_target())
        && let Ok(mut edits) = edits.get_mut(section)
    {
        edits.set_if_neq(SectionEdits::Unsaved);
    }
}

type SectionMarks = (
    &'static SectionStage,
    Has<TakenFromStore>,
    &'static SectionEdits,
);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Origin {
    Unchanged,
    Kept,
    Generated,
}

fn cooled(
    coverage: &mut MessageReader<ColumnCoverage>,
    loading: &ColumnLoading,
    out: &mut Vec<ColumnPos>,
) {
    out.clear();
    out.extend(
        coverage
            .read()
            .filter_map(|change| match *change {
                ColumnCoverage::Left(column) => Some(column),
                ColumnCoverage::Entered(_) | ColumnCoverage::Unlit(_) => None,
            })
            .filter(|&column| !loading.is_column_loaded(column)),
    );
    out.sort_unstable();
    out.dedup();
}

pub(crate) fn report_cold_columns(
    mut coverage: MessageReader<ColumnCoverage>,
    loading: Option<Single<&ColumnLoading>>,
    mut store: ResMut<ColumnStoreLink>,
    mut columns: Local<Vec<ColumnPos>>,
) {
    let Some(loading) = loading else {
        coverage.clear();
        return;
    };
    cooled(&mut coverage, &loading, &mut columns);
    for &column in &*columns {
        store.check_written(column);
    }
}

pub(crate) fn write_cold_columns(
    mut coverage: MessageReader<ColumnCoverage>,
    dims: Option<Single<(&ColumnLoading, &ColumnIndex)>>,
    columns: Query<&ColumnSections>,
    marks: Query<SectionMarks>,
    snapshots: ColumnSnapshots,
    mut store: ResMut<ColumnStoreLink>,
    mut scheduled: ResMut<ScheduledTicks>,
    time: Res<GameTime>,
    mut cold: Local<Vec<ColumnPos>>,
) {
    let now = GameTick(time.0);
    let Some(dims) = dims else {
        coverage.clear();
        return;
    };
    let (loading, index) = dims.into_inner();
    cooled(&mut coverage, loading, &mut cold);
    for &column in &*cold {
        let Some(slot) = index.get(&column) else {
            continue;
        };
        let Ok(column_sections) = columns.get(slot.entity) else {
            continue;
        };
        let Some(rows) = section_rows(column_sections) else {
            continue;
        };
        let taken = scheduled.take_column(column, rows, now);
        let Some(origin) = origin(column_sections, &marks) else {
            continue;
        };
        match origin {
            Origin::Unchanged if !taken.changed => continue,
            Origin::Unchanged | Origin::Generated | Origin::Kept => {}
        }
        if let Some(stored) = snapshots.take_saved(slot.entity) {
            store.put(column, restamp(stored, taken, now));
        }
    }
}

fn restamp(mut stored: StoredColumn, handed: HandedTicks, now: GameTick) -> StoredColumn {
    stored.last_update = now.0;
    stored.ticks = handed.ticks;
    stored
}

pub(crate) fn save_loaded_columns(
    dims: Query<(&ColumnLoading, &ColumnIndex)>,
    columns: Query<&ColumnSections>,
    snapshots: ColumnSnapshots,
    mut store: ResMut<ColumnStoreLink>,
    mut scheduled: ResMut<ScheduledTicks>,
    time: Res<GameTime>,
    mut marks: Query<(
        &'static SectionStage,
        Has<TakenFromStore>,
        &'static mut SectionEdits,
    )>,
    mut commands: Commands,
    request: Res<SaveRequest>,
) {
    let now = GameTick(time.0);
    for (loading, index) in &dims {
        for column in loading.loaded_columns() {
            let Some(slot) = index.get(&column) else {
                continue;
            };
            let Ok(column_sections) = columns.get(slot.entity) else {
                continue;
            };
            let Some(rows) = section_rows(column_sections) else {
                continue;
            };
            let copied = scheduled.copy_column(column, rows, now);
            let unchanged = match *request {
                SaveRequest::Dirty => !has_unsaved(column_sections, &marks.as_readonly()),
                SaveRequest::All | SaveRequest::Last => {
                    origin(column_sections, &marks.as_readonly()) == Some(Origin::Unchanged)
                }
            };
            if unchanged && !copied.changed {
                continue;
            }
            let Some(stored) = snapshots.take_saved(slot.entity) else {
                continue;
            };
            scheduled.note_recorded(column, &copied.ticks);
            store.put(column, restamp(stored, copied, now));
            for lookup in column_sections.iter() {
                if let SectionLookup::Loaded(section) = lookup
                    && let Ok((_, _, mut edits)) = marks.get_mut(section)
                {
                    edits.set_if_neq(SectionEdits::Saved);
                }
            }
        }
    }
    if *request == SaveRequest::Last {
        store.put_waiting_generated();
    }
    commands.remove_resource::<SaveRequest>();
}

fn has_unsaved(column: &ColumnSections, marks: &Query<SectionMarks>) -> bool {
    column.iter().any(|lookup| {
        matches!(lookup, SectionLookup::Loaded(section)
            if marks.get(section).is_ok_and(|(_, _, edits)| *edits == SectionEdits::Unsaved))
    })
}

fn origin(column: &ColumnSections, marks: &Query<SectionMarks>) -> Option<Origin> {
    let mut any_taken = false;
    let mut all_taken = true;
    let mut any_changed = false;
    for lookup in column.iter() {
        let SectionLookup::Loaded(section) = lookup else {
            return None;
        };
        let (stage, taken, edits) = marks.get(section).ok()?;
        if *stage != SectionStage::Loaded {
            return None;
        }
        any_taken |= taken;
        all_taken &= taken;
        any_changed |= *edits == SectionEdits::Unsaved;
    }
    Some(if all_taken && !any_changed {
        Origin::Unchanged
    } else if any_taken || any_changed {
        Origin::Kept
    } else {
        Origin::Generated
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_app::App;
    use bevy_ecs::lifecycle::{Discard, Insert};
    use bevy_ecs::prelude::resource_exists;
    use bevy_ecs::schedule::IntoScheduleConfigs;
    use bevy_ecs::world::World;
    use mcrs_engine_store::StoreInput;
    use mcrs_minecraft_anvil::StoredTick;
    use mcrs_minecraft_block_entity::{SavedBlockEntity, TypedBlockEntity};
    use mcrs_minecraft_block_key::block_keys::Block;
    use mcrs_minecraft_chunk::ChunkBlocks;
    use mcrs_minecraft_chunk::voxel_palette::BiomePalette;
    use mcrs_minecraft_engine_dimension::InDimension;
    use mcrs_minecraft_engine_section::BlockEntity;
    use mcrs_minecraft_engine_section::{ColumnSlot, SectionIndex, SectionStates, Ticking};
    use mcrs_minecraft_heightmap::ColumnHeightmapSet;
    use mcrs_minecraft_random_tick::{SubTick, TickKey};
    use mcrs_minecraft_scheduled_tick::TickUrgency;
    use mcrs_minecraft_simulation_queue::PositionedTick;
    use mcrs_minecraft_volume::ColumnLayout;
    use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos, SectionPos};

    #[derive(Resource, Default)]
    struct Dirty(bool);

    fn collect_dirty(
        columns: Query<&ColumnSections>,
        marks: Query<SectionMarks>,
        mut out: ResMut<Dirty>,
    ) {
        out.0 = columns.iter().any(|column| has_unsaved(column, &marks));
    }

    #[test]
    fn only_a_changed_section_makes_its_column_dirty() {
        let mut app = App::new();
        app.init_resource::<Dirty>();
        app.add_systems(bevy_app::Update, collect_dirty);
        let section = app
            .world_mut()
            .spawn((SectionStage::Loaded, SectionEdits::Saved))
            .id();
        let mut column = ColumnSections::new(0, 1);
        column.set_loaded(0, section);
        app.world_mut().spawn(column);
        app.update();
        assert!(!app.world().resource::<Dirty>().0);

        app.world_mut()
            .entity_mut(section)
            .insert(SectionEdits::Unsaved);
        app.update();
        assert!(app.world().resource::<Dirty>().0);
    }

    #[test]
    fn a_block_entity_marks_its_section_when_it_comes_changes_or_leaves() {
        let mut app = App::new();
        app.add_observer(mark_block_entity::<Insert<(BlockEntityInSection, BlockEntity)>>);
        app.add_observer(mark_block_entity::<Discard<(BlockEntityInSection, BlockEntity)>>);
        let section = app.world_mut().spawn(SectionEdits::Saved).id();
        let chest = |seed| {
            BlockEntity(
                SavedBlockEntity::from_typed(TypedBlockEntity::chest(
                    BlockPos::new(0, 0, 0),
                    "loot".to_owned(),
                    seed,
                ))
                .unwrap(),
            )
        };
        let world = app.world_mut();
        let take_mark = |world: &mut World| {
            let marked = *world.get::<SectionEdits>(section).unwrap();
            world.entity_mut(section).insert(SectionEdits::Saved);
            marked
        };
        let entity = world.spawn((BlockEntityInSection(section), chest(0))).id();
        assert_eq!(take_mark(world), SectionEdits::Unsaved, "it comes");
        world.entity_mut(entity).insert(chest(1));
        assert_eq!(take_mark(world), SectionEdits::Unsaved, "it changes");
        world.entity_mut(entity).remove::<BlockEntity>();
        assert_eq!(take_mark(world), SectionEdits::Unsaved, "it loses its data");
        world.entity_mut(entity).insert(chest(2));
        assert_eq!(take_mark(world), SectionEdits::Unsaved, "its data returns");
        let other = world.spawn(SectionEdits::Saved).id();
        world.entity_mut(entity).insert(BlockEntityInSection(other));
        assert_eq!(take_mark(world), SectionEdits::Unsaved, "it moves away");
        world
            .entity_mut(entity)
            .insert(BlockEntityInSection(section));
        assert_eq!(take_mark(world), SectionEdits::Unsaved, "it moves in");
        world.despawn(entity);
        assert_eq!(take_mark(world), SectionEdits::Unsaved, "it leaves");
    }

    #[test]
    fn each_save_writes_the_scheduled_ticks_and_keeps_them_in_the_queue() {
        let pos = BlockPos::new(1, 2, 3);
        let kind = Block::Stone.id();
        let column = ColumnPos::new(0, 0);
        let section_pos = SectionPos::from(pos);
        for request in [SaveRequest::Dirty, SaveRequest::All] {
            let mut scheduled = ScheduledTicks::default();
            scheduled.block_ticks.schedule(PositionedTick {
                pos,
                kind,
                key: TickKey {
                    due: GameTick(10),
                    priority: TickUrgency::Normal,
                    sequence: SubTick::runtime(GameTick(1), 1),
                },
            });
            let mut app = App::new();
            app.insert_resource(scheduled);
            app.insert_resource(GameTime(1));
            app.insert_resource(ColumnStoreLink::default());
            app.add_systems(
                bevy_app::Update,
                save_loaded_columns.run_if(resource_exists::<SaveRequest>),
            );
            let dim = app.world_mut().spawn_empty().id();
            let section = app
                .world_mut()
                .spawn((
                    SectionStage::Loaded,
                    SectionEdits::Saved,
                    section_pos,
                    InDimension(dim),
                    BiomePalette::default(),
                ))
                .id();
            let mut sections = SectionIndex::new();
            sections.insert(section_pos, section);
            assert!(sections.land(
                section_pos,
                section,
                ChunkBlocks::new(SectionStates::homogeneous(BlockStateId::AIR)),
                None,
                Ticking::Static,
            ));
            let mut column_sections = ColumnSections::new(0, 1);
            column_sections.set_loaded(0, section);
            let heightmaps =
                ColumnHeightmapSet::new(ColumnLayout::new(0, 1).expect("a column extent"));
            let entity = app.world_mut().spawn((column_sections, heightmaps)).id();
            let loading = ColumnLoading::bounded(0..=0).with_tickets([column]);
            let mut index = ColumnIndex::default();
            index.insert(column, ColumnSlot { entity });
            app.world_mut()
                .entity_mut(dim)
                .insert((loading, index, sections));

            for save in ["first", "second"] {
                app.insert_resource(request);
                app.update();
                let mut sent = Vec::new();
                app.world_mut()
                    .resource_mut::<ColumnStoreLink>()
                    .take_sent(&mut sent);
                let [StoreInput::Put { key, chunk }] = sent.as_slice() else {
                    panic!("the {save} {request:?} save sends {} inputs", sent.len());
                };
                assert_eq!(*key, column);
                assert_eq!(
                    chunk.chunk.ticks.block,
                    [StoredTick::new(pos, kind, 9, TickUrgency::Normal)],
                    "the ticks that the {save} {request:?} save writes"
                );
                assert!(
                    app.world()
                        .resource::<ScheduledTicks>()
                        .block_ticks
                        .contains(pos, kind),
                    "the {save} {request:?} save removes the tick from the queue"
                );
            }

            app.world_mut().entity_mut(section).insert(TakenFromStore);
            app.insert_resource(ScheduledTicks::default());
            app.insert_resource(request);
            app.update();
            let mut sent = Vec::new();
            app.world_mut()
                .resource_mut::<ColumnStoreLink>()
                .take_sent(&mut sent);
            assert!(
                sent.is_empty(),
                "a {request:?} save writes no column that the store gave and nothing changed"
            );
        }
    }
}
