use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::entity::Entity;
use bevy_ecs::lifecycle::{Discard, Insert};
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{
    Commands, Component, Has, Local, On, ParamSet, Query, Res, ResMut, Single,
};
use bevy_ecs::resource::Resource;
use mcrs_minecraft_engine_block_update::BlockPlaced;
use mcrs_minecraft_engine_column_lifecycle::{
    ColumnCoverage, ColumnLightSettled, ColumnLoading, LightGated,
};
use mcrs_minecraft_engine_section::{
    BlockEntity, ColumnIndex, ColumnSections, InSection, SectionLookup, SectionStage,
};
use mcrs_voxel::ColumnPos;

use crate::column_snapshot::{ColumnSnapshots, section_rows};
use crate::column_store::ColumnStoreLink;
use crate::scheduled_ticks::{HandedTicks, ScheduledTicks};
use crate::section_edits::SectionEdits;
use crate::stored_columns_landing::TakenFromStore;
use mcrs_minecraft_anvil::StoredColumn;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_minecraft_random_tick::GameTick;

#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveRequest {
    Dirty,
    All,
}

#[derive(Component, Clone, Copy, Debug, Default)]
#[component(storage = "SparseSet")]
pub struct ColumnLightFinal;

pub(crate) fn mark_final_light(
    mut settled: MessageReader<ColumnLightSettled>,
    indices: Query<&ColumnIndex>,
    mut commands: Commands,
) {
    for &ColumnLightSettled(column) in settled.read() {
        for index in &indices {
            if let Some(slot) = index.get(&column) {
                commands.entity(slot.entity).try_insert(ColumnLightFinal);
            }
        }
    }
}

pub(crate) fn mark_changed_sections(
    mut placed: MessageReader<BlockPlaced>,
    mut edits: Query<&mut SectionEdits>,
) {
    for placed in placed.read() {
        if let Ok(mut edits) = edits.get_mut(placed.chunk) {
            edits.set_if_neq(SectionEdits::Unsaved);
        }
    }
}

pub(crate) fn mark_added_block_entity(
    added: On<Insert<(InSection, BlockEntity)>>,
    links: Query<&InSection>,
    edits: Query<&mut SectionEdits>,
) {
    mark_section_of(added.entity, &links, edits);
}

pub(crate) fn mark_replaced_block_entity(
    replaced: On<Discard<(InSection, BlockEntity)>>,
    links: Query<&InSection>,
    edits: Query<&mut SectionEdits>,
) {
    mark_section_of(replaced.entity, &links, edits);
}

fn mark_section_of(
    block_entity: Entity,
    links: &Query<&InSection>,
    mut edits: Query<&mut SectionEdits>,
) {
    if let Ok(&InSection(section)) = links.get(block_entity)
        && let Ok(mut edits) = edits.get_mut(section)
    {
        edits.set_if_neq(SectionEdits::Unsaved);
    }
}

type SectionMarks = (
    &'static SectionStage,
    Has<TakenFromStore>,
    Option<&'static SectionEdits>,
);

fn unsaved(edits: Option<&SectionEdits>) -> bool {
    edits == Some(&SectionEdits::Unsaved)
}

type ColumnMarks = (&'static ColumnSections, Has<ColumnLightFinal>);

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
    columns: Query<ColumnMarks>,
    marks: Query<SectionMarks>,
    snapshots: ColumnSnapshots,
    light_gated: Option<Res<LightGated>>,
    mut store: ResMut<ColumnStoreLink>,
    mut scheduled: Option<ResMut<ScheduledTicks>>,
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
        let Ok((column_sections, light_final)) = columns.get(slot.entity) else {
            continue;
        };
        let Some(rows) = section_rows(column_sections) else {
            continue;
        };
        let taken = scheduled
            .as_deref_mut()
            .map(|scheduled| scheduled.take_column(column, rows, now));
        let Some(origin) = origin(column_sections, &marks) else {
            continue;
        };
        let unlit = light_gated.is_some() && !light_final;
        let ticks_changed = taken.as_ref().is_some_and(|taken| taken.changed);
        match origin {
            Origin::Unchanged if !ticks_changed => continue,
            Origin::Generated if unlit && !ticks_changed => continue,
            Origin::Unchanged | Origin::Generated | Origin::Kept => {}
        }
        if let Some(stored) = snapshots.take_unlit(slot.entity) {
            store.put(column, restamp(stored, taken, now));
        }
    }
}

fn restamp(mut stored: StoredColumn, ticks: Option<HandedTicks>, now: GameTick) -> StoredColumn {
    stored.last_update = now.0;
    if let Some(ticks) = ticks {
        stored.ticks = ticks.ticks;
    }
    stored
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "runs only on a save request, and each snapshot moves into the column store"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(9))]
pub(crate) fn save_dirty_loaded_columns(
    dims: Query<(&ColumnLoading, &ColumnIndex)>,
    columns: Query<ColumnMarks>,
    snapshots: ColumnSnapshots,
    mut store: ResMut<ColumnStoreLink>,
    mut scheduled: Option<ResMut<ScheduledTicks>>,
    time: Res<GameTime>,
    mut edits: Query<&mut SectionEdits>,
    mut commands: Commands,
    request: Option<Res<SaveRequest>>,
) {
    if request.as_deref() != Some(&SaveRequest::Dirty) {
        return;
    }
    let now = GameTick(time.0);
    for (loading, index) in &dims {
        for column in loading.loaded_columns() {
            let Some(slot) = index.get(&column) else {
                continue;
            };
            let Ok((column_sections, _)) = columns.get(slot.entity) else {
                continue;
            };
            let Some(rows) = section_rows(column_sections) else {
                continue;
            };
            let copied = scheduled
                .as_deref()
                .map(|scheduled| scheduled.copy_column(column, rows, now));
            let dirty = dirty_sections(column_sections, |section| unsaved(edits.get(section).ok()));
            let ticks_changed = copied.as_ref().is_some_and(|copied| copied.changed);
            if dirty.is_empty() && !ticks_changed {
                continue;
            }
            let Some(stored) = snapshots.take_unlit(slot.entity) else {
                continue;
            };
            if let (Some(scheduled), Some(copied)) = (scheduled.as_deref_mut(), &copied) {
                scheduled.note_recorded(column, &copied.ticks);
            }
            store.put(column, restamp(stored, copied, now));
            for section in dirty {
                if let Ok(mut edits) = edits.get_mut(section) {
                    edits.set_if_neq(SectionEdits::Saved);
                }
            }
        }
    }
    commands.remove_resource::<SaveRequest>();
}

fn dirty_sections(column: &ColumnSections, unsaved: impl Fn(Entity) -> bool) -> Vec<Entity> {
    column
        .iter()
        .filter_map(|lookup| match lookup {
            SectionLookup::Loaded(section) if unsaved(section) => Some(section),
            _ => None,
        })
        .collect()
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "runs only on a save request, and each snapshot moves into the column store"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(7))]
pub(crate) fn save_all_loaded_columns(
    dims: Query<(&ColumnLoading, &ColumnIndex)>,
    columns: Query<&ColumnSections>,
    snapshots: ColumnSnapshots,
    mut store: ResMut<ColumnStoreLink>,
    mut scheduled: Option<ResMut<ScheduledTicks>>,
    time: Res<GameTime>,
    mut commands: Commands,
    request: Option<Res<SaveRequest>>,
    mut marks: ParamSet<(Query<SectionMarks>, Query<&mut SectionEdits>)>,
) {
    if request.as_deref() != Some(&SaveRequest::All) {
        return;
    }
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
            let copied = scheduled
                .as_deref()
                .map(|scheduled| scheduled.copy_column(column, rows, now));
            let ticks_changed = copied.as_ref().is_some_and(|copied| copied.changed);
            if !ticks_changed && origin(column_sections, &marks.p0()) == Some(Origin::Unchanged) {
                continue;
            }
            if let Some(stored) = snapshots.take_unlit(slot.entity) {
                if let (Some(scheduled), Some(copied)) = (scheduled.as_deref_mut(), &copied) {
                    scheduled.note_recorded(column, &copied.ticks);
                }
                store.put(column, restamp(stored, copied, now));
            }
        }
    }
    for mut edits in &mut marks.p1() {
        edits.set_if_neq(SectionEdits::Saved);
    }
    commands.remove_resource::<SaveRequest>();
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
        any_changed |= unsaved(edits);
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
    use bevy_ecs::world::World;
    use mcrs_engine_store::StoreInput;
    use mcrs_minecraft_anvil::StoredTick;
    use mcrs_minecraft_block_entity::GeneratedBlockEntity;
    use mcrs_minecraft_block_key::block_keys::Block;
    use mcrs_minecraft_chunk::ChunkBlocks;
    use mcrs_minecraft_chunk::voxel_palette::BiomePalette;
    use mcrs_minecraft_engine_dimension::InDimension;
    use mcrs_minecraft_engine_section::{ColumnSlot, SectionIndex, SectionStates, Ticking};
    use mcrs_minecraft_heightmap::ColumnHeightmapSet;
    use mcrs_minecraft_random_tick::{SubTick, TickKey};
    use mcrs_minecraft_scheduled_tick::TickUrgency;
    use mcrs_minecraft_simulation_queue::PositionedTick;
    use mcrs_minecraft_volume::ColumnLayout;
    use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos, SectionPos};

    #[derive(Resource, Default)]
    struct Dirty(Vec<Entity>);

    fn collect_dirty(
        columns: Query<&ColumnSections>,
        marks: Query<SectionMarks>,
        mut out: ResMut<Dirty>,
    ) {
        out.0.clear();
        for column in &columns {
            out.0 = dirty_sections(column, |section| {
                marks.get(section).is_ok_and(|(_, _, edits)| unsaved(edits))
            });
        }
    }

    #[test]
    fn only_a_changed_section_is_dirty() {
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
        assert!(app.world().resource::<Dirty>().0.is_empty());

        app.world_mut()
            .entity_mut(section)
            .insert(SectionEdits::Unsaved);
        app.update();
        assert_eq!(app.world().resource::<Dirty>().0, [section]);
    }

    #[test]
    fn a_block_entity_marks_its_section_when_it_comes_changes_or_leaves() {
        let mut app = App::new();
        app.add_observer(mark_added_block_entity);
        app.add_observer(mark_replaced_block_entity);
        let section = app.world_mut().spawn(SectionEdits::Saved).id();
        let chest = |seed| {
            BlockEntity(GeneratedBlockEntity::chest(
                BlockPos::new(0, 0, 0),
                "loot".to_owned(),
                seed,
            ))
        };
        let world = app.world_mut();
        let take_mark = |world: &mut World| {
            let marked = *world.get::<SectionEdits>(section).unwrap();
            world.entity_mut(section).insert(SectionEdits::Saved);
            marked
        };
        let entity = world.spawn((InSection(section), chest(0))).id();
        assert_eq!(take_mark(world), SectionEdits::Unsaved, "it comes");
        world.entity_mut(entity).insert(chest(1));
        assert_eq!(take_mark(world), SectionEdits::Unsaved, "it changes");
        world.entity_mut(entity).remove::<BlockEntity>();
        assert_eq!(take_mark(world), SectionEdits::Unsaved, "it loses its data");
        world.entity_mut(entity).insert(chest(2));
        assert_eq!(take_mark(world), SectionEdits::Unsaved, "its data returns");
        let other = world.spawn(SectionEdits::Saved).id();
        world.entity_mut(entity).insert(InSection(other));
        assert_eq!(take_mark(world), SectionEdits::Unsaved, "it moves away");
        world.entity_mut(entity).insert(InSection(section));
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
                (save_dirty_loaded_columns, save_all_loaded_columns),
            );
            let dim = app.world_mut().spawn_empty().id();
            let section = app
                .world_mut()
                .spawn((
                    SectionStage::Loaded,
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
