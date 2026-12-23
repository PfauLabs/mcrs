use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageReader;
use bevy_ecs::prelude::{
    Commands, Component, Local, ParamSet, Query, Res, ResMut, Resource, Single, With,
};
use mcrs_engine_store::{ChunkVersion, StoreOutput, VersionedChunk};
use mcrs_minecraft_anvil::{StoredColumn, StoredSection};
use mcrs_minecraft_engine_column_lifecycle::SectionSimulation;
use mcrs_minecraft_engine_dimension::{Dimension, InDimension};
use mcrs_minecraft_engine_section::{
    BlockEntityPos, ColumnIndex, InSection, RandomTickIndex, SectionIndex, SectionStage,
    SectionStageChanged, SectionStages, Ticking, spawn_block_entities,
};
use mcrs_minecraft_nbt::nbt_tag::{NbtCompound, NbtTag};
use mcrs_voxel::{BlockPos, ColumnPos, SectionPos};
use rustc_hash::FxHashMap;

use crate::column_production::ColumnProduction;
use crate::column_store::ColumnOrigin;
use crate::column_store::{
    ColumnRead, ColumnStoreLink, ColumnStoreOutput, FetchedAnswer, ReadFrom,
};
use crate::heightmap::PendingColumnHeightmaps;
use crate::scheduled_ticks::ScheduledTicks;
use crate::stored_column::{
    ColumnRecord, ColumnStructures, CustomBlockEntity, LandedCustomBlockEntity, RawBlockEntities,
};

#[derive(Component, Clone, Copy, Debug, Default)]
#[component(storage = "SparseSet")]
pub struct TakenFromStore;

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
) {
    for change in stages.p0().read() {
        match change.to {
            SectionStage::Unloading => {
                store.release_refused(ColumnPos::from(change.pos), change.section);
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
        if (store.origin(column) == ColumnOrigin::Generation && !store.generates())
            || stages.get(change.section) != Some(SectionStage::Loading)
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
    mut answers: Local<Vec<StoreOutput<ColumnPos, StoredColumn>>>,
    mut scheduled: Option<ResMut<ScheduledTicks>>,
) {
    let (dim, section_index, simulation) = dim.into_inner();
    let section_index = section_index.into_inner();
    answers.extend(store.outputs());
    for answer in answers.drain(..) {
        if let StoreOutput::Failed { key } = answer {
            refuse_column(&mut store, &production, key, &mut stages);
            continue;
        }
        let (column, version) = match &answer {
            StoreOutput::Found { key, chunk } => (*key, chunk.version),
            StoreOutput::Missing { key }
            | StoreOutput::Unreadable { key }
            | StoreOutput::Failed { key } => (*key, ChunkVersion::default()),
        };
        if store
            .read_of(column)
            .is_none_or(|read| version < read.at_least)
        {
            continue;
        }
        let missing = matches!(
            answer,
            StoreOutput::Missing { .. } | StoreOutput::Unreadable { .. }
        );
        if missing
            && store
                .read_of(column)
                .is_some_and(|read| read.from == ReadFrom::Store)
            && store.read_generated(column)
        {
            continue;
        }
        let Some(read) = store.take_read(column) else {
            continue;
        };
        let from = read.from;
        let found = found_chunk(answer);
        store.check_written(column);
        let reads_store = production.reads_store(column);
        let answer = if let Some(chunk) = found {
            let (kept, landed) = if !reads_store {
                (None, Some(chunk.chunk))
            } else if read.sections.is_empty() {
                (Some(chunk), None)
            } else {
                (Some(chunk.clone()), Some(chunk.chunk))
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
                    from,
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
            kept.map(|chunk| match from {
                ReadFrom::Store => FetchedAnswer::Stored(chunk),
                ReadFrom::Generation => FetchedAnswer::Generated(chunk.chunk),
            })
        } else {
            drop_sections(&read, &mut stages);
            Some(FetchedAnswer::Unheld)
        };
        if reads_store && let Some(answer) = answer {
            store.push_fetched(column, answer);
        }
    }
}

fn found_chunk(answer: ColumnStoreOutput) -> Option<VersionedChunk<StoredColumn>> {
    match answer {
        StoreOutput::Found { chunk, .. } => Some(chunk),
        StoreOutput::Missing { .. }
        | StoreOutput::Unreadable { .. }
        | StoreOutput::Failed { .. } => None,
    }
}

fn refuse_column(
    store: &mut ColumnStoreLink,
    production: &ColumnProduction,
    column: ColumnPos,
    stages: &mut SectionStages,
) {
    if store
        .read_of(column)
        .is_none_or(|read| read.from != ReadFrom::Generation)
    {
        return;
    }
    let Some(mut read) = store.take_read(column) else {
        return;
    };
    read.sections.retain(|&section| {
        let held = stages.get(section) == Some(SectionStage::Fetching);
        if held {
            stages.set(section, SectionStage::Loading);
        }
        held
    });
    store.check_written(column);
    store.refuse(column, read.sections);
    if production.reads_store(column) {
        store.push_fetched(column, FetchedAnswer::Unheld);
    }
}

fn drop_sections(read: &ColumnRead, stages: &mut SectionStages) {
    let next = match read.from {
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
        block_entities,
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
        let mut entity = commands.entity(section);
        entity.try_insert(content.biomes);
        if landing.from == ReadFrom::Store {
            entity.try_insert(TakenFromStore);
        }
        stages.set(section, SectionStage::Loaded);
        landed_rows.push(pos.y);
    }
    let block_entities = block_entities
        .into_iter()
        .filter(|entry| landed_rows.contains(&(entry.position().y >> SectionPos::BITS)))
        .collect();
    let dim = InDimension(landing.dim);
    spawn_block_entities(commands.reborrow(), dim, block_entities);
    land_unknown_block_entities(
        commands.reborrow(),
        dim,
        landing.column,
        landing.index,
        &landed_rows,
        landing.sections,
        positions,
        unknown_block_entities,
    );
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

fn land_unknown_block_entities(
    mut commands: Commands<'_, '_>,
    dim: InDimension,
    column: ColumnPos,
    index: &SectionIndex,
    landed_rows: &[i32],
    sections: &[Entity],
    positions: &Query<&SectionPos>,
    entries: Vec<NbtCompound>,
) {
    let mut raw_by_row: std::collections::BTreeMap<i32, Vec<_>> = std::collections::BTreeMap::new();
    for mut entry in entries {
        if entry.get_string("id").is_some()
            && let (Some(x), Some(y), Some(z)) =
                (entry.get_int("x"), entry.get_int("y"), entry.get_int("z"))
        {
            let block_pos = BlockPos::new(x, y, z);
            let section_pos = SectionPos::from(block_pos);
            if section_pos.x == column.x
                && section_pos.z == column.z
                && landed_rows.contains(&section_pos.y)
                && let Some(section) = index.get(section_pos)
            {
                let mut id = None;
                entry.child_tags.retain_mut(|(key, value)| {
                    if key == "id"
                        && id.is_none()
                        && let NbtTag::String(text) = value
                    {
                        id = Some(std::mem::take(text));
                        return false;
                    }
                    !matches!(key.as_str(), "id" | "x" | "y" | "z")
                });
                if let Some(id) = id {
                    commands.spawn((
                        BlockEntityPos(block_pos),
                        dim,
                        InSection(section),
                        CustomBlockEntity { id, data: entry },
                        LandedCustomBlockEntity,
                    ));
                    continue;
                }
            }
        }
        if let Some(y) = entry.get_int("y") {
            raw_by_row
                .entry(y >> SectionPos::BITS)
                .or_default()
                .push(entry);
        }
    }
    for &section in sections {
        let Ok(&pos) = positions.get(section) else {
            continue;
        };
        if let Some(raw) = raw_by_row.remove(&pos.y) {
            commands.entity(section).try_insert(RawBlockEntities(raw));
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use mcrs_minecraft_chunk::VoxelPalette;

    use mcrs_minecraft_resource::ResourceLocationBuf;

    use crate::column_generation::{GenerationPin, GenerationWant};
    use bevy_ecs::message::{MessageRegistry, Messages};
    use bevy_ecs::system::RunSystemOnce;
    use bevy_ecs::world::World;
    use mcrs_engine_store::StoreInput;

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
            .receive_generated(vec![StoreOutput::Found {
                key: column,
                chunk: VersionedChunk {
                    version: ChunkVersion::default(),
                    chunk: stored,
                },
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
        world
            .resource_mut::<ColumnStoreLink>()
            .receive(vec![StoreOutput::Missing { key: column }]);
        world.run_system_once(land_stored_columns).unwrap();
        let mut asks = Vec::new();
        world
            .resource_mut::<ColumnStoreLink>()
            .take_generation_asks(&mut asks);
        assert_eq!(
            asks,
            [GenerationWant {
                column,
                pin: GenerationPin::Ticket
            }],
            "a column read for its sections goes to the world generator pinned by its ticket"
        );

        world
            .resource_mut::<ColumnStoreLink>()
            .receive(vec![StoreOutput::Failed { key: column }]);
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
    fn a_slow_store_keeps_its_reads_in_the_window_and_every_column_lands() {
        use std::collections::VecDeque;

        use crate::column_store::GET_WINDOW;

        let columns: Vec<ColumnPos> = (0..i32::try_from(GET_WINDOW * 3).unwrap())
            .map(|x| ColumnPos::new(x, 0))
            .collect();
        let mut world = World::new();
        MessageRegistry::register_message::<SectionStageChanged>(&mut world);
        world.init_resource::<PendingColumnHeightmaps>();
        world.init_resource::<PendingColumnFacts>();
        let mut index = SectionIndex::new();
        let dim = world.spawn_empty().id();
        let mut store = ColumnStoreLink::default();
        let sections: Vec<Entity> = columns
            .iter()
            .map(|column| {
                let pos = SectionPos::new(column.x, 0, column.z);
                let section = world
                    .spawn((SectionStage::Fetching, pos, InDimension(dim)))
                    .id();
                index.insert(pos, section);
                store.take(*column, section);
                section
            })
            .collect();
        world.entity_mut(dim).insert((Dimension, index));
        world.insert_resource(store);
        world.init_resource::<ColumnProduction>();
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

        let mut disk: VecDeque<ColumnPos> = VecDeque::new();
        let mut sent = Vec::new();
        for _ in 0..columns.len() {
            world.resource_mut::<ColumnStoreLink>().take_sent(&mut sent);
            disk.extend(sent.drain(..).filter_map(|input| match input {
                StoreInput::Get { key } => Some(key),
                _ => None,
            }));
            assert!(
                disk.len() <= GET_WINDOW,
                "{} reads wait in the store, over the window of {GET_WINDOW}",
                disk.len()
            );
            let answers: Vec<_> = disk
                .drain(..disk.len().min(2))
                .map(|key| StoreOutput::Found {
                    key,
                    chunk: VersionedChunk {
                        version: ChunkVersion::default(),
                        chunk: stored.clone(),
                    },
                })
                .collect();
            if answers.is_empty() {
                break;
            }
            world.resource_mut::<ColumnStoreLink>().receive(answers);
            world.run_system_once(land_stored_columns).unwrap();
        }

        for section in sections {
            assert_eq!(
                world.get::<SectionStage>(section),
                Some(&SectionStage::Loaded)
            );
        }
        assert!(world.resource::<ColumnStoreLink>().reads.is_empty());
    }
}
