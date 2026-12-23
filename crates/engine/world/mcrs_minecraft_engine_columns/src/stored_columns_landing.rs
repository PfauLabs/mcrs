use core::time::Duration;

use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{
    Commands, Component, Local, ParamSet, Query, Res, ResMut, Resource, Single, With,
};
use bevy_platform::time::Instant;
use mcrs_engine_store::{ChunkVersion, VersionedChunk};
use mcrs_minecraft_anvil::{StoredColumn, StoredSection};
use mcrs_minecraft_engine_bus::WallClock;
use mcrs_minecraft_engine_column_lifecycle::SectionSimulation;
use mcrs_minecraft_engine_dimension::Dimension;
use mcrs_minecraft_engine_section::{
    ColumnIndex, RandomTickIndex, SectionIndex, SectionStage, SectionStageChanged, SectionStages,
    Ticking, spawn_block_entities,
};
use mcrs_voxel::{ColumnPos, RegionPos, SectionPos};
use rustc_hash::FxHashMap;
use tracing::info_span;

use crate::column_generation::{GenerationAnswer, GenerationOutcome};
use crate::column_production::ColumnProduction;
use crate::column_store::ColumnOrigin;
use crate::column_store::{Answer, Arrived, ColumnRead, ColumnStoreLink, FetchedAnswer, ReadFrom};
use crate::heightmap::PendingColumnHeightmaps;
use crate::scheduled_ticks::ScheduledTicks;
use crate::section_edits::SectionEdits;
use crate::stored_column::{ColumnRecord, ColumnStructures, RawBlockEntities};

#[derive(Component, Clone, Copy, Debug, Default)]
#[component(storage = "SparseSet")]
pub struct TakenFromStore;

const LANDING_TARGET: Duration = Duration::from_millis(10);
const FIRST_NANOS_PER_UNIT: u64 = 7_000;
const MIN_LANDING_UNITS: u64 = 64;
const MAX_LANDING_UNITS: u64 = 1 << 20;
const AVERAGE_WEIGHT: u64 = 4;

#[derive(Resource, Debug)]
pub(crate) struct LandingPace {
    target_nanos: u64,
    nanos_per_unit: u64,
    budget: u64,
    landed: u64,
    started: Option<Instant>,
}

impl Default for LandingPace {
    fn default() -> Self {
        Self::new(LANDING_TARGET)
    }
}

impl LandingPace {
    pub(crate) fn new(target: Duration) -> Self {
        let mut pace = Self {
            target_nanos: nanos(target),
            nanos_per_unit: FIRST_NANOS_PER_UNIT,
            budget: 0,
            landed: 0,
            started: None,
        };
        pace.budget = pace.units();
        pace
    }

    fn units(&self) -> u64 {
        (self.target_nanos / self.nanos_per_unit.max(1)).clamp(MIN_LANDING_UNITS, MAX_LANDING_UNITS)
    }

    fn start(&mut self, now: Instant) {
        self.started = Some(now);
    }

    fn add_landed(&mut self, units: u64) {
        self.landed = self.landed.saturating_add(units);
    }

    fn record(&mut self, elapsed: Duration) {
        let landed = core::mem::take(&mut self.landed);
        if landed == 0 {
            return;
        }
        let sample = nanos(elapsed) / landed;
        self.nanos_per_unit = (self.nanos_per_unit - self.nanos_per_unit / AVERAGE_WEIGHT)
            .saturating_add(sample / AVERAGE_WEIGHT);
        self.budget = self.units();
    }
}

fn nanos(duration: Duration) -> u64 {
    u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX)
}

pub(crate) fn landing_waits(store: Res<ColumnStoreLink>) -> bool {
    store.has_arrived()
}

pub(crate) fn landing_clock_runs(pace: Res<LandingPace>) -> bool {
    pace.started.is_some()
}

#[cfg_attr(
    all(mcrs_lint, not(target_family = "wasm")),
    expect(
        mcrs::blocking_in_system,
        reason = "the landing budget is calibrated from the measured landing time of earlier ticks, the one clock input that RFD 71 accepts; the landing loop reads no clock"
    )
)]
pub(crate) fn start_landing_clock(mut pace: ResMut<LandingPace>) {
    pace.start(Instant::now());
}

#[cfg_attr(
    all(mcrs_lint, not(target_family = "wasm")),
    expect(
        mcrs::blocking_in_system,
        reason = "the landing budget is calibrated from the measured landing time of earlier ticks, the one clock input that RFD 71 accepts; the landing loop reads no clock"
    )
)]
pub(crate) fn measure_landing(mut pace: ResMut<LandingPace>) {
    if let Some(started) = pace.started.take() {
        pace.record(Instant::now().saturating_duration_since(started));
    }
}

#[derive(Resource, Default, Debug)]
pub struct PendingColumnFacts(pub FxHashMap<(Entity, ColumnPos), (ColumnStructures, ColumnRecord)>);

pub(crate) fn column_facts_pending(pending: Res<PendingColumnFacts>) -> bool {
    !pending.0.is_empty()
}

pub(crate) fn attach_column_facts(
    mut pending: ResMut<PendingColumnFacts>,
    indices: Query<&ColumnIndex>,
    mut commands: Commands,
) {
    for ((dim, column), (structures, extras)) in pending.0.drain() {
        let Some(slot) = indices.get(dim).ok().and_then(|index| index.get(&column)) else {
            continue;
        };
        commands
            .entity(slot.entity)
            .try_insert((structures, extras));
    }
}

pub(crate) fn fetch_loading_columns(
    mut stages: ParamSet<(MessageReader<SectionStageChanged>, SectionStages)>,
    mut loading: Local<Vec<SectionStageChanged>>,
    mut store: ResMut<ColumnStoreLink>,
    mut production: ResMut<ColumnProduction>,
) {
    for change in stages.p0().read() {
        match change.to {
            SectionStage::Unloading => {
                let column = ColumnPos::from(change.pos);
                if store.release_refused(column, change.section) {
                    production.recheck_ring(column);
                }
            }
            SectionStage::Loading if change.from != Some(SectionStage::Fetching) => {
                loading.push(*change);
            }
            _ => {}
        }
    }
    let mut stages = stages.p1();
    for change in loading.drain(..) {
        let column = ColumnPos::from(change.pos);
        if stages.get(change.section) != Some(SectionStage::Loading)
            || store.refuses(column, change.section)
        {
            continue;
        }
        stages.set(change.section, SectionStage::Fetching);
        store.take(column, change.section);
    }
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "allocates only for a column that the store returns in this tick, and the landed sections move into the section entities"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(3))]
pub(crate) fn land_stored_columns(
    dim: Single<(Entity, &mut SectionIndex, Option<&SectionSimulation>), With<Dimension>>,
    mut random_ticks: Option<ResMut<RandomTickIndex>>,
    mut store: ResMut<ColumnStoreLink>,
    production: Res<ColumnProduction>,
    mut stages: SectionStages,
    positions: Query<&SectionPos>,
    mut pending_heightmaps: ResMut<PendingColumnHeightmaps>,
    mut pending_facts: ResMut<PendingColumnFacts>,
    mut commands: Commands,
    mut scheduled: Option<ResMut<ScheduledTicks>>,
    mut answers: Local<Vec<Arrived>>,
    mut pace: ResMut<LandingPace>,
) {
    let _span = info_span!("world::column_landing").entered();
    let (dim, section_index, simulation) = dim.into_inner();
    let section_index = section_index.into_inner();
    let units = store.take_landing(
        pace.budget,
        |column| production.view_distance(column),
        &mut answers,
    );
    pace.add_landed(units);
    for arrived in answers.drain(..) {
        let Some((column, found)) = read_arrived(&mut store, &production, &mut stages, arrived)
        else {
            continue;
        };
        let Some(read) = store.take_read(column) else {
            continue;
        };
        let from = read.from;
        store.check_written(column);
        let reads_store = production.reads_store(column);
        let answer = if let Some(chunk) = found {
            let into_sections = read
                .sections
                .iter()
                .any(|&section| stages.get(section) == Some(SectionStage::Fetching));
            if into_sections {
                let landing = Landing {
                    dim,
                    index: &mut *section_index,
                    random_ticks: random_ticks.as_deref_mut(),
                    simulation,
                    facts: &mut pending_facts,
                    column,
                    sections: &read.sections,
                    from,
                };
                land_column(
                    landing,
                    chunk.chunk,
                    &mut stages,
                    &positions,
                    commands.reborrow(),
                    &mut pending_heightmaps,
                    scheduled.as_deref_mut(),
                );
                store.note_landed();
                Some(FetchedAnswer::Landed)
            } else if reads_store {
                Some(match from {
                    ReadFrom::Store => FetchedAnswer::Stored(chunk),
                    ReadFrom::Generation => {
                        store.put_generated(column, chunk.chunk.clone());
                        FetchedAnswer::Generated(chunk.chunk)
                    }
                })
            } else {
                if from == ReadFrom::Generation {
                    store.put_generated(column, chunk.chunk);
                }
                None
            }
        } else {
            drop_sections(&read, from, &mut stages);
            Some(FetchedAnswer::Unheld)
        };
        if let Some(stored) = landed {
            let landing = Landing {
                dim,
                index: &mut *section_index,
                random_ticks: random_ticks.as_deref_mut(),
                simulation,
                facts: &mut pending_facts,
                column,
                sections: &read.sections,
                from: read.from,
            };
            land_column(
                landing,
                stored,
                &mut stages,
                &positions,
                commands.reborrow(),
                &mut pending_heightmaps,
                scheduled.as_deref_mut(),
            );
        }
        if let Some(chunk) = kept {
            store.push_fetched(column, Ok(chunk));
        }
    }
    store.close_supply_pass();
}

fn read_arrived(
    store: &mut ColumnStoreLink,
    production: &ColumnProduction,
    stages: &mut SectionStages,
    arrived: Arrived,
) -> Option<(ColumnPos, Option<VersionedChunk<StoredColumn>>)> {
    let GenerationAnswer { column, outcome } = match arrived.answer {
        Answer::Stored(answer) => return store.read_stored(*answer),
        Answer::Generated(answer) => answer,
    };
    if !store.awaits_generation(column) {
        if let GenerationOutcome::Generated(chunk) = outcome {
            store.put_generated(column, *chunk);
        }
        return None;
    }
    match outcome {
        GenerationOutcome::Generated(chunk) => Some((
            column,
            Some(VersionedChunk {
                version: ChunkVersion::default(),
                chunk: *chunk,
            }),
        )),
        GenerationOutcome::Missing => Some((column, None)),
        GenerationOutcome::Failed => {
            refuse_column(store, production, column, stages);
            None
        }
    }
}

const READ_RETRY_MILLIS: u64 = 5_000;

pub(crate) fn read_retry_due(clock: Res<WallClock>, mut last: Local<u64>) -> bool {
    let due = clock.unix_millis.saturating_sub(*last) >= READ_RETRY_MILLIS;
    if due {
        *last = clock.unix_millis;
    }
    due
}

pub(crate) fn retry_unreadable_columns(
    clock: Res<WallClock>,
    mut store: ResMut<ColumnStoreLink>,
    mut production: ResMut<ColumnProduction>,
    stages: Query<&SectionStage>,
    mut unreadable: Local<Vec<ColumnPos>>,
) {
    unreadable.extend(store.unreadable_columns());
    unreadable.retain(|&column| {
        let sections = store.retain_sections(column, |section| {
            stages.get(section) == Ok(&SectionStage::Fetching)
        });
        let needed = sections > 0 || production.is_viewed(column);
        if !needed {
            store.take_read(column);
            production.stop_fetching(column);
        }
        needed
    });
    unreadable.sort_unstable_by_key(|&column| {
        (RegionPos::from(column), store.last_probe(column), column)
    });
    for region in unreadable.chunk_by(|&a, &b| RegionPos::from(a) == RegionPos::from(b)) {
        if let Some(&probe) = region.first() {
            store.probe(probe, clock.unix_millis);
        }
    }
    unreadable.clear();
}

fn give_up_column(
    store: &mut ColumnStoreLink,
    production: &ColumnProduction,
    column: ColumnPos,
    stages: &mut SectionStages,
    reason: NoColumn,
) {
    let Some(mut read) = store.take_read(column) else {
        return;
    };
    let next = match reason {
        NoColumn::Refused => SectionStage::Loading,
        NoColumn::Abandoned => SectionStage::Unloading,
    };
    read.sections.retain(|&section| {
        let held = stages.get(section) == Some(SectionStage::Fetching);
        if held {
            stages.set(section, next);
        }
        held
    });
    if reason == NoColumn::Refused {
        store.refuse(column, read.sections);
    }
}

fn drop_sections(read: &ColumnRead, from: ReadFrom, stages: &mut SectionStages) {
    let next = match from {
        ReadFrom::Store => SectionStage::Loading,
        ReadFrom::Generation => SectionStage::Unloading,
    };
    for &section in &read.sections {
        if stages.get(section) == Some(SectionStage::Fetching) {
            stages.set(section, next);
        }
    }
}

struct Landing<'a> {
    dim: Entity,
    index: &'a mut SectionIndex,
    random_ticks: Option<&'a mut RandomTickIndex>,
    simulation: Option<&'a SectionSimulation>,
    facts: &'a mut PendingColumnFacts,
    column: ColumnPos,
    sections: &'a [Entity],
    from: ReadFrom,
}

fn ticking(simulation: Option<&SectionSimulation>, pos: SectionPos) -> Ticking {
    if simulation.is_some_and(|simulation| simulation.is_entity_ticking(pos)) {
        Ticking::RandomTicked
    } else {
        Ticking::Static
    }
}

fn land_column(
    mut landing: Landing<'_>,
    stored: StoredColumn,
    stages: &mut SectionStages,
    positions: &Query<&SectionPos>,
    mut commands: Commands<'_, '_>,
    pending_heightmaps: &mut PendingColumnHeightmaps,
    scheduled: Option<&mut ScheduledTicks>,
) {
    let StoredColumn {
        min_section_y,
        sections,
        mut block_entities,
        unknown_block_entities,
        heightmaps,
        structures,
        inhabited_time,
        last_update,
        retrogen,
        post_processing,
        upgrade_data,
        blending_data,
        mut ticks,
        ..
    } = stored;
    let mut contents: Vec<Option<StoredSection>> = sections.into_iter().map(Some).collect();
    let mut landed_rows: Vec<i32> = Vec::new();
    for &section in landing.sections {
        if stages.get(section) != Some(SectionStage::Fetching) {
            continue;
        }
        let Ok(&pos) = positions.get(section) else {
            continue;
        };
        let content = pos
            .y
            .checked_sub(min_section_y)
            .and_then(|index| usize::try_from(index).ok())
            .and_then(|index| contents.get_mut(index))
            .and_then(Option::take);
        let Some(content) = content else {
            stages.set(section, SectionStage::Loading);
            continue;
        };
        let random_ticks = landing.random_ticks.as_deref_mut();
        let ticking = ticking(landing.simulation, pos);
        if !landing
            .index
            .land(pos, section, content.blocks, random_ticks, ticking)
        {
            stages.set(section, SectionStage::Loading);
            continue;
        }
        let held =
            block_entities.extract_if(.., |entry| entry.position().y >> SectionPos::BITS == pos.y);
        spawn_block_entities(commands.reborrow(), section, held);
        let mut entity = commands.entity(section);
        entity.try_insert((content.biomes, SectionEdits::Saved));
        if landing.from == ReadFrom::Store {
            entity.try_insert(TakenFromStore);
        }
        stages.set(section, SectionStage::Loaded);
        landed_rows.push(pos.y);
    }
    let mut raw_by_row: std::collections::BTreeMap<i32, Vec<_>> = std::collections::BTreeMap::new();
    for entry in unknown_block_entities {
        if let Some(y) = entry.get_int("y") {
            raw_by_row
                .entry(y >> SectionPos::BITS)
                .or_default()
                .push(entry);
        }
    }
    for &section in landing.sections {
        let Ok(&pos) = positions.get(section) else {
            continue;
        };
        if let Some(raw) = raw_by_row.remove(&pos.y) {
            commands.entity(section).try_insert(RawBlockEntities(raw));
        }
    }
    if !landed_rows.is_empty() {
        landing.facts.0.insert(
            (landing.dim, landing.column),
            (
                ColumnStructures(structures),
                ColumnRecord {
                    inhabited_time,
                    last_update,
                    retrogen,
                    post_processing,
                    upgrade_data,
                    blending_data,
                },
            ),
        );
    }
    if let Some(scheduled) = scheduled {
        ticks.retain_rows(&landed_rows);
        scheduled.hold(&ticks);
    }
    if !landing.sections.is_empty() {
        pending_heightmaps
            .0
            .insert((landing.dim, landing.column), heightmaps);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use mcrs_minecraft_chunk::VoxelPalette;
    use mcrs_minecraft_engine_dimension::InDimension;

    use mcrs_minecraft_resource::ResourceLocationBuf;

    use crate::column_generation::{ColumnWant, GenerationPin, WantKind};
    use bevy_ecs::message::{MessageRegistry, Messages};
    use bevy_ecs::system::RunSystemOnce;
    use bevy_ecs::world::World;
    use mcrs_engine_store::{StoreInput, StoreOutput};

    pub(crate) fn empty_chunk() -> VersionedChunk<StoredColumn> {
        VersionedChunk {
            version: ChunkVersion::default(),
            chunk: empty_column(),
        }
    }

    pub(crate) fn empty_column() -> StoredColumn {
        StoredColumn::new(
            mcrs_minecraft_chunk_key::chunk_status_keys::ChunkStatus::Full,
            0,
            mcrs_minecraft_heightmap::ColumnHeightmapSet::new(
                mcrs_minecraft_volume::ColumnLayout::new(0, 1).expect("a column extent"),
            ),
        )
    }

    #[test]
    fn column_facts_live_once_on_the_column_and_survive_the_snapshot() {
        use crate::column_snapshot::ColumnSnapshots;
        use mcrs_minecraft_anvil::{ChunkStructures, RetroGen};
        use mcrs_minecraft_chunk::ChunkBlocks;
        use mcrs_minecraft_chunk::voxel_palette::BiomePalette;
        use mcrs_minecraft_engine_dimension::DimensionTypeConfig;
        use mcrs_minecraft_engine_section::{SectionStates, reconcile_columns};
        use mcrs_voxel::BlockStateId;

        const ROWS: i32 = 3;
        let column = ColumnPos::new(1, 2);
        let mut world = World::new();
        MessageRegistry::register_message::<SectionStageChanged>(&mut world);
        world.init_resource::<PendingColumnHeightmaps>();
        world.init_resource::<PendingColumnFacts>();
        world.init_resource::<LandingPace>();
        let mut index = SectionIndex::new();
        let dim = world.spawn_empty().id();
        let sections: Vec<Entity> = (0..ROWS)
            .map(|y| {
                let pos = SectionPos::new(column.x, y, column.z);
                let section = world
                    .spawn((SectionStage::Fetching, pos, InDimension(dim)))
                    .id();
                index.insert(pos, section);
                section
            })
            .collect();
        world.entity_mut(dim).insert((
            Dimension,
            index,
            ColumnIndex::default(),
            DimensionTypeConfig::new(0, 16 * ROWS as u32),
        ));

        let mut stored = empty_column();
        stored.sections = (0..ROWS)
            .map(|_| {
                StoredSection::new(
                    ChunkBlocks::new(SectionStates::homogeneous(BlockStateId::AIR)),
                    BiomePalette::default(),
                    None,
                    None,
                )
            })
            .collect();
        stored.inhabited_time = 77;
        stored.retrogen = Some(RetroGen {
            target_status: mcrs_minecraft_chunk_key::chunk_status_keys::ChunkStatus::Full,
            statuses_to_rerun: Vec::new(),
            has_below_zero_retrogen: false,
            missing_bedrock: Vec::new(),
        });
        stored.structures = ChunkStructures {
            references: [(
                ResourceLocationBuf::read("minecraft:village").unwrap(),
                [ColumnPos::new(0, 0)].into(),
            )]
            .into(),
            ..Default::default()
        };
        let expected_structures = stored.structures.clone();

        let mut store = ColumnStoreLink::default();
        for &section in &sections {
            store.take(column, section);
        }
        store.receive(vec![StoreOutput::Found {
            key: column,
            chunk: VersionedChunk {
                version: ChunkVersion::default(),
                chunk: stored,
            },
        }]);
        world.insert_resource(store);
        world.init_resource::<ColumnProduction>();
        world.run_system_once(land_stored_columns).unwrap();
        world.run_system_once(reconcile_columns).unwrap();
        world.run_system_once(attach_column_facts).unwrap();

        assert_eq!(world.query::<&ColumnStructures>().iter(&world).count(), 1);
        assert_eq!(world.query::<&ColumnRecord>().iter(&world).count(), 1);
        let entity = world.get::<ColumnIndex>(dim).unwrap()[&column].entity;
        let maps = mcrs_minecraft_heightmap::ColumnHeightmapSet::new(
            mcrs_minecraft_volume::ColumnLayout::new(0, 1).expect("a column extent"),
        );
        world
            .entity_mut(entity)
            .insert((maps.surface, maps.solid, maps.motion, maps.no_leaves));
        let snapshot = world
            .run_system_once(move |snapshots: ColumnSnapshots| snapshots.take(entity))
            .unwrap()
            .expect("the column is whole");
        assert_eq!(snapshot.structures, expected_structures);
        assert_eq!(snapshot.inhabited_time, 77);
        assert!(snapshot.retrogen.is_some());
        assert_eq!(snapshot.sections.len(), ROWS as usize);
    }

    #[test]
    fn sections_from_a_generated_answer_land_as_generated_and_the_cell_puts_no_column() {
        let column = ColumnPos::new(1, 2);
        let mut world = World::new();
        MessageRegistry::register_message::<SectionStageChanged>(&mut world);
        world.init_resource::<PendingColumnHeightmaps>();
        world.init_resource::<PendingColumnFacts>();
        world.init_resource::<LandingPace>();
        let mut index = SectionIndex::new();
        let dim = world.spawn_empty().id();
        let sections: Vec<Entity> = (0..2)
            .map(|y| {
                let pos = SectionPos::new(column.x, y, column.z);
                let section = world
                    .spawn((SectionStage::Fetching, pos, InDimension(dim)))
                    .id();
                index.insert(pos, section);
                section
            })
            .collect();
        world.entity_mut(dim).insert((Dimension, index));
        let mut stored = empty_column();
        stored.sections = (0..2)
            .map(|_| {
                StoredSection::new(
                    mcrs_minecraft_chunk::ChunkBlocks::new(
                        mcrs_minecraft_engine_section::SectionStates::homogeneous(
                            mcrs_voxel::BlockStateId::AIR,
                        ),
                    ),
                    VoxelPalette::default(),
                    None,
                    None,
                )
            })
            .collect();

        let mut store = ColumnStoreLink::default();
        store.generate_through_world();
        for &section in &sections {
            store.take(column, section);
        }
        store.receive(vec![StoreOutput::Missing { key: column }]);
        world.insert_resource(store);
        world.init_resource::<ColumnProduction>();
        world.run_system_once(land_stored_columns).unwrap();
        world
            .resource_mut::<ColumnStoreLink>()
            .receive_generated(vec![GenerationAnswer {
                column,
                outcome: GenerationOutcome::Generated(Box::new(stored)),
            }]);
        world.run_system_once(land_stored_columns).unwrap();

        let mut sent = Vec::new();
        world.resource_mut::<ColumnStoreLink>().take_sent(&mut sent);
        let puts = sent
            .iter()
            .filter(|input| matches!(input, StoreInput::Put { key, .. } if *key == column))
            .count();
        assert_eq!(
            puts, 0,
            "the dimension stores the answer of the world generator, not the cell"
        );
        for section in sections {
            assert_eq!(
                world.get::<SectionStage>(section),
                Some(&SectionStage::Loaded)
            );
            assert!(!world.entity(section).contains::<TakenFromStore>());
        }
    }

    #[test]
    fn a_generated_column_that_nothing_reads_any_more_is_written_once() {
        let column = ColumnPos::new(1, 2);
        let mut world = World::new();
        MessageRegistry::register_message::<SectionStageChanged>(&mut world);
        world.init_resource::<PendingColumnHeightmaps>();
        world.init_resource::<PendingColumnFacts>();
        world.init_resource::<LandingPace>();
        let dim = world.spawn_empty().id();
        world
            .entity_mut(dim)
            .insert((Dimension, SectionIndex::new()));
        let mut store = ColumnStoreLink::default();
        store.generate_through_world();
        store.receive_generated(vec![GenerationAnswer {
            column,
            outcome: GenerationOutcome::Generated(Box::new(empty_column())),
        }]);
        world.insert_resource(store);
        world.init_resource::<ColumnProduction>();
        world.run_system_once(land_stored_columns).unwrap();

        let mut sent = Vec::new();
        world.resource_mut::<ColumnStoreLink>().take_sent(&mut sent);
        let puts = sent
            .iter()
            .filter(|input| matches!(input, StoreInput::Put { key, .. } if *key == column))
            .count();
        assert_eq!(puts, 1, "an arrived column that lands nowhere is written");
    }

    #[test]
    fn a_column_whose_sections_leave_during_its_generation_is_written_once_and_read_later() {
        let column = ColumnPos::new(1, 2);
        let pos = SectionPos::new(column.x, 0, column.z);
        let mut world = World::new();
        MessageRegistry::register_message::<SectionStageChanged>(&mut world);
        world.init_resource::<PendingColumnHeightmaps>();
        world.init_resource::<PendingColumnFacts>();
        world.init_resource::<LandingPace>();
        world.init_resource::<ColumnProduction>();
        let dim = world.spawn_empty().id();
        let gone = world
            .spawn((SectionStage::Fetching, pos, InDimension(dim)))
            .id();
        let mut index = SectionIndex::new();
        index.insert(pos, gone);
        world.entity_mut(dim).insert((Dimension, index));
        let mut store = ColumnStoreLink::default();
        store.generate_through_world();
        store.take(column, gone);
        store.receive(vec![StoreOutput::Missing { key: column }]);
        world.insert_resource(store);
        world.run_system_once(land_stored_columns).unwrap();
        world
            .resource_mut::<ColumnStoreLink>()
            .take_sent(&mut Vec::new());

        world.despawn(gone);
        world
            .resource_mut::<ColumnStoreLink>()
            .receive_generated(vec![GenerationAnswer {
                column,
                outcome: GenerationOutcome::Generated(Box::new(column_of_rows(1))),
            }]);
        world.run_system_once(land_stored_columns).unwrap();
        let mut sent = Vec::new();
        world.resource_mut::<ColumnStoreLink>().take_sent(&mut sent);
        let [StoreInput::Put { key, chunk }] = sent.as_slice() else {
            panic!("a column that lands in no section is written once: {sent:?}");
        };
        assert_eq!(*key, column);

        let back = world
            .spawn((SectionStage::Fetching, pos, InDimension(dim)))
            .id();
        let mut index = world.get_mut::<SectionIndex>(dim).unwrap();
        index.insert(pos, back);
        let mut store = world.resource_mut::<ColumnStoreLink>();
        store.take(column, back);
        store.receive(vec![StoreOutput::Found {
            key: column,
            chunk: chunk.clone(),
        }]);
        world.run_system_once(land_stored_columns).unwrap();
        assert_eq!(
            world.get::<SectionStage>(back),
            Some(&SectionStage::Loaded),
            "the written column answers a later read with no new generation"
        );
        assert!(world.entity(back).contains::<TakenFromStore>());
    }

    fn move_section(world: &mut World, section: Entity, to: SectionStage) {
        let from = world.get::<SectionStage>(section).copied();
        let pos = *world.get::<SectionPos>(section).unwrap();
        let dim = world.get::<InDimension>(section).unwrap().0;
        world.entity_mut(section).insert(to);
        let mut messages = world.resource_mut::<Messages<SectionStageChanged>>();
        messages.clear();
        messages.write(SectionStageChanged {
            section,
            pos,
            dim,
            from,
            to,
        });
        world.run_system_once(fetch_loading_columns).unwrap();
    }

    #[test]
    fn a_column_whose_generation_failed_keeps_its_sections_loading_until_the_last_one_leaves() {
        let column = ColumnPos::new(1, 2);
        let mut world = World::new();
        MessageRegistry::register_message::<SectionStageChanged>(&mut world);
        world.init_resource::<PendingColumnHeightmaps>();
        world.init_resource::<PendingColumnFacts>();
        world.init_resource::<LandingPace>();
        let mut index = SectionIndex::new();
        let dim = world.spawn_empty().id();
        let [first, second] = [0, 1].map(|y| {
            let pos = SectionPos::new(column.x, y, column.z);
            let section = world.spawn((pos, InDimension(dim))).id();
            index.insert(pos, section);
            section
        });
        world.entity_mut(dim).insert((Dimension, index));
        let mut store = ColumnStoreLink::default();
        store.generate_through_world();
        world.insert_resource(store);
        world.init_resource::<ColumnProduction>();

        move_section(&mut world, first, SectionStage::Loading);
        let mut asks = Vec::new();
        world
            .resource_mut::<ColumnStoreLink>()
            .take_generation_asks(&mut asks);
        assert_eq!(
            asks,
            [ColumnWant {
                column,
                pin: GenerationPin::Ticket,
                kind: WantKind::IfMissing,
            }],
            "a column read for its sections wants the world generator pinned by its ticket"
        );
        world
            .resource_mut::<ColumnStoreLink>()
            .receive(vec![StoreOutput::Missing { key: column }]);
        world.run_system_once(land_stored_columns).unwrap();
        assert_eq!(
            world.get::<SectionStage>(first),
            Some(&SectionStage::Fetching),
            "a missing answer leaves the column to the generator that its want reached"
        );

        world
            .resource_mut::<ColumnStoreLink>()
            .receive_generated(vec![GenerationAnswer {
                column,
                outcome: GenerationOutcome::Failed,
            }]);
        world.run_system_once(land_stored_columns).unwrap();
        assert_eq!(
            world.get::<SectionStage>(first),
            Some(&SectionStage::Loading),
            "a refused section waits for its ticket to leave"
        );
        move_section(&mut world, second, SectionStage::Loading);
        assert_eq!(
            world.get::<SectionStage>(second),
            Some(&SectionStage::Loading)
        );
        let mut store = world.resource_mut::<ColumnStoreLink>();
        store.take_sent(&mut Vec::new());
        assert!(store.reads.is_empty());
        assert!(store.is_idle());

        move_section(&mut world, first, SectionStage::Unloading);
        move_section(&mut world, first, SectionStage::Loading);
        assert!(
            world.resource::<ColumnStoreLink>().reads.is_empty(),
            "the column stays refused while one of its sections is held"
        );
        move_section(&mut world, first, SectionStage::Unloading);
        move_section(&mut world, second, SectionStage::Unloading);
        move_section(&mut world, second, SectionStage::Loading);
        assert_eq!(
            world.get::<SectionStage>(second),
            Some(&SectionStage::Fetching),
            "a new ticket asks for the column again"
        );
        assert!(
            world
                .resource::<ColumnStoreLink>()
                .reads
                .contains_key(&column)
        );
    }

    #[test]
    fn an_unreadable_column_is_read_again_while_a_section_needs_it_and_is_never_generated() {
        let column = ColumnPos::new(1, 2);
        let mut world = World::new();
        MessageRegistry::register_message::<SectionStageChanged>(&mut world);
        world.init_resource::<PendingColumnHeightmaps>();
        world.init_resource::<PendingColumnFacts>();
        world.init_resource::<LandingPace>();
        world.init_resource::<ColumnProduction>();
        world.spawn((Dimension, SectionIndex::new()));
        let section = world.spawn(SectionStage::Fetching).id();
        let mut store = ColumnStoreLink::default();
        store.generate_through_world();
        store.take(column, section);
        store.put(column, empty_column());
        store.receive(vec![
            StoreOutput::Missing { key: column },
            StoreOutput::Unreadable { key: column },
        ]);
        store.take_sent(&mut Vec::new());
        store.take_generation_asks(&mut Vec::new());
        world.insert_resource(store);
        world.insert_resource(WallClock { unix_millis: 5_000 });

        world.run_system_once(land_stored_columns).unwrap();
        world.run_system_once(retry_unreadable_columns).unwrap();
        let mut store = world.resource_mut::<ColumnStoreLink>();
        assert!(
            store.is_unreadable(column),
            "a column stays withheld while its next read is on the way"
        );
        let mut asks = Vec::new();
        store.take_generation_asks(&mut asks);
        assert!(asks.is_empty());
        let mut sent = Vec::new();
        store.take_sent(&mut sent);
        assert!(matches!(sent.as_slice(), [StoreInput::Get { key }] if *key == column));

        store.receive(vec![StoreOutput::Unreadable { key: column }]);
        world.run_system_once(land_stored_columns).unwrap();
        assert!(world.resource::<ColumnStoreLink>().is_unreadable(column));
        world.despawn(section);
        world.run_system_once(retry_unreadable_columns).unwrap();
        assert!(world.resource::<ColumnStoreLink>().reads.is_empty());
    }

    #[test]
    fn a_slow_store_sends_no_get_while_arrived_bytes_exceed_the_budget_and_every_column_lands() {
        use std::collections::VecDeque;

        const COLUMNS: i32 = 24;
        let mut world = World::new();
        MessageRegistry::register_message::<SectionStageChanged>(&mut world);
        world.init_resource::<PendingColumnHeightmaps>();
        world.init_resource::<PendingColumnFacts>();
        world.init_resource::<LandingPace>();
        let mut stored = empty_column();
        stored.sections = vec![StoredSection::new(
            mcrs_minecraft_chunk::ChunkBlocks::new(
                mcrs_minecraft_engine_section::SectionStates::homogeneous(
                    mcrs_voxel::BlockStateId::AIR,
                ),
            ),
            VoxelPalette::default(),
            None,
            None,
        )];
        let budget = crate::column_store::tests::bytes_of(&stored);
        let dim = world.spawn_empty().id();
        let sections: Vec<Entity> = (0..COLUMNS)
            .map(|x| {
                world
                    .spawn((
                        SectionStage::Fetching,
                        SectionPos::new(x, 0, 0),
                        InDimension(dim),
                    ))
                    .id()
            })
            .collect();
        let mut index = SectionIndex::new();
        for (x, &section) in (0..COLUMNS).zip(&sections) {
            index.insert(SectionPos::new(x, 0, 0), section);
        }
        world.entity_mut(dim).insert((Dimension, index));
        world.insert_resource(
            ColumnStoreLink::default()
                .with_arrived_budget(budget)
                .with_decoded_bytes(budget),
        );
        world.init_resource::<ColumnProduction>();

        let mut disk: VecDeque<ColumnPos> = VecDeque::new();
        let mut sent = Vec::new();
        let mut waiting = sections.iter().zip(0..COLUMNS);
        let mut held_while_over = 0;
        for _ in 0..COLUMNS * 4 {
            let answers: Vec<_> = disk
                .drain(..disk.len().min(3))
                .map(|key| StoreOutput::Found {
                    key,
                    chunk: VersionedChunk {
                        version: ChunkVersion::default(),
                        chunk: stored.clone(),
                    },
                })
                .collect();
            let mut store = world.resource_mut::<ColumnStoreLink>();
            store.receive(answers);
            for (&section, x) in waiting.by_ref().take(2) {
                store.take(ColumnPos::new(x, 0), section);
            }
            store.take_sent(&mut sent);
            let over = store.arrived_bytes() > budget;
            let gets = sent
                .drain(..)
                .filter_map(|input| match input {
                    StoreInput::Get { key } => Some(key),
                    _ => None,
                })
                .inspect(|key| disk.push_back(*key))
                .count();
            if over {
                assert_eq!(
                    gets, 0,
                    "a Get left while the arrived bytes exceed the budget"
                );
                held_while_over += 1;
            }
            world.run_system_once(land_stored_columns).unwrap();
        }

        assert!(held_while_over > 0, "the budget never held a Get");
        for section in sections {
            assert_eq!(
                world.get::<SectionStage>(section),
                Some(&SectionStage::Loaded)
            );
        }
        assert!(world.resource::<ColumnStoreLink>().reads.is_empty());
    }

    fn column_of_rows(rows: usize) -> StoredColumn {
        let mut stored = empty_column();
        stored.sections = (0..rows)
            .map(|_| {
                StoredSection::new(
                    mcrs_minecraft_chunk::ChunkBlocks::new(
                        mcrs_minecraft_engine_section::SectionStates::homogeneous(
                            mcrs_voxel::BlockStateId::AIR,
                        ),
                    ),
                    VoxelPalette::default(),
                    None,
                    None,
                )
            })
            .collect();
        stored
    }

    #[test]
    fn each_tick_lands_the_nearest_columns_within_the_budget_and_every_column_lands() {
        use mcrs_minecraft_engine_session::ChunkTrackingView;

        const COLUMNS: i32 = 9;
        const ROWS: usize = 24;
        const WIDE: usize = 80;
        let budget = MIN_LANDING_UNITS;
        let mut world = World::new();
        MessageRegistry::register_message::<SectionStageChanged>(&mut world);
        world.init_resource::<PendingColumnHeightmaps>();
        world.init_resource::<PendingColumnFacts>();
        world.insert_resource(LandingPace::new(Duration::ZERO));
        let dim = world.spawn_empty().id();
        let mut index = SectionIndex::new();
        let sections: Vec<Entity> = (0..COLUMNS)
            .map(|x| {
                let pos = SectionPos::new(x, 0, 0);
                let section = world
                    .spawn((SectionStage::Fetching, pos, InDimension(dim)))
                    .id();
                index.insert(pos, section);
                section
            })
            .collect();
        world.entity_mut(dim).insert((Dimension, index));
        let mut store = ColumnStoreLink::default();
        let mut production = ColumnProduction::default();
        let mut views = vec![ChunkTrackingView::new(
            SectionPos::new(COLUMNS - 1, 0, 0),
            2,
            2,
        )];
        production.screen(&mut views, None, &mut store);
        for (x, &section) in (0..COLUMNS).zip(&sections) {
            store.take(ColumnPos::new(x, 0), section);
        }
        let wide = COLUMNS - 1;
        store.receive(
            [3, 0, wide, 6, 1, 5, 7, 2, 4]
                .into_iter()
                .map(|x| StoreOutput::Found {
                    key: ColumnPos::new(x, 0),
                    chunk: VersionedChunk {
                        version: ChunkVersion::default(),
                        chunk: column_of_rows(if x == wide { WIDE } else { ROWS }),
                    },
                })
                .collect(),
        );
        world.insert_resource(store);
        world.insert_resource(production);

        let mut order = Vec::new();
        let mut ticks = Vec::new();
        for _ in 0..COLUMNS {
            world.run_system_once(land_stored_columns).unwrap();
            let landed: Vec<i32> = (0..COLUMNS)
                .zip(&sections)
                .filter(|&(x, &section)| {
                    !order.contains(&x)
                        && world.get::<SectionStage>(section) == Some(&SectionStage::Loaded)
                })
                .map(|(x, _)| x)
                .collect();
            let units: u64 = landed
                .iter()
                .map(|&x| if x == wide { WIDE } else { ROWS })
                .map(|rows| u64::try_from(rows).unwrap())
                .sum();
            assert!(
                units <= budget || landed.len() == 1,
                "a tick landed {units} units over a budget of {budget}: {landed:?}"
            );
            order.extend(&landed);
            if !landed.is_empty() {
                ticks.push(landed);
            }
        }

        assert_eq!(
            ticks,
            [vec![wide], vec![6, 7], vec![4, 5], vec![2, 3], vec![0, 1]],
            "the column of the view lands first even over the budget, then the nearest"
        );
        assert!(!world.resource::<ColumnStoreLink>().has_arrived());
    }

    #[test]
    fn a_column_read_for_a_view_and_its_sections_lands_once_and_the_view_reads_the_dimension() {
        use crate::column_production::Lights;
        use mcrs_minecraft_engine_column_lifecycle::ColumnLoading;

        let column = ColumnPos::new(0, 0);
        let mut store = ColumnStoreLink::default();
        store.generate_through_world();
        let mut production = ColumnProduction::default();
        let loading = ColumnLoading::bounded(0..=0);
        let mut pending = Vec::new();
        production.want(column, &store);
        production.move_wanted(Some(&loading), &mut store, Lights::No, &mut pending);
        assert!(
            store.reads.contains_key(&column),
            "the view reads the column"
        );
        store.take_sent(&mut Vec::new());
        store.take_generation_asks(&mut Vec::new());

        let loading = loading.with_tickets([column]);
        let mut world = World::new();
        MessageRegistry::register_message::<SectionStageChanged>(&mut world);
        world.init_resource::<PendingColumnHeightmaps>();
        world.init_resource::<PendingColumnFacts>();
        world.init_resource::<LandingPace>();
        let dim = world.spawn_empty().id();
        let pos = SectionPos::new(column.x, 0, column.z);
        let section = world
            .spawn((SectionStage::Fetching, pos, InDimension(dim)))
            .id();
        let mut index = SectionIndex::new();
        index.insert(pos, section);
        world.entity_mut(dim).insert((Dimension, index));
        store.take(column, section);
        store.take_generation_asks(&mut Vec::new());
        store.receive(vec![StoreOutput::Missing { key: column }]);
        store.receive_generated(vec![GenerationAnswer {
            column,
            outcome: GenerationOutcome::Generated(Box::new(column_of_rows(1))),
        }]);
        world.insert_resource(store);
        world.insert_resource(production);
        world.run_system_once(land_stored_columns).unwrap();
        assert_eq!(
            world.get::<SectionStage>(section),
            Some(&SectionStage::Loaded)
        );

        let mut store = world.remove_resource::<ColumnStoreLink>().unwrap();
        let mut production = world.remove_resource::<ColumnProduction>().unwrap();
        for _ in 0..2 {
            production.take_store_answers(&mut store, Lights::No);
            production.move_wanted(Some(&loading), &mut store, Lights::No, &mut pending);
        }
        let mut sent = Vec::new();
        store.take_sent(&mut sent);
        let mut asks = Vec::new();
        store.take_generation_asks(&mut asks);
        assert!(
            sent.is_empty(),
            "a landed column is neither read again nor kept in the store: {sent:?}"
        );
        assert!(asks.is_empty(), "a landed column is not generated again");
        assert!(
            production.holds(column),
            "the view waits for the column of the dimension"
        );
    }
}
