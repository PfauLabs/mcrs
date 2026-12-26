use std::marker::PhantomData;
use std::num::NonZeroUsize;

use bevy_app::{App, AppExit, FixedUpdate, Plugin, SubApp};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{MessageWriter, Messages};
use bevy_ecs::observer::On;
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::common_conditions::{not, resource_exists_and_changed};
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemCondition, SystemSet};
use bevy_ecs::system::{Local, Res, ResMut, SystemParam};
use bevy_ecs::world::World;
use bevy_tasks::{ComputeTaskPool, ParallelSliceMut, TaskPool};
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_behaviour::{BlockBehaviour, WorldKinds, WriteKind};
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_dimension_key::registry_keys::Dimension as DimensionKey;
use mcrs_minecraft_engine_block_update::{
    BlockBroken, BlockDrops, BlockSetRequest, ItemDropped, NoBlockLoot,
};
use mcrs_minecraft_engine_column_lifecycle::SectionSimulation;
use mcrs_minecraft_engine_section::{RandomListing, RandomTickIndex, SectionIndex};
use mcrs_minecraft_engine_tick::{GamePause, TickSet, TickState, messages_pending};
use mcrs_minecraft_engine_world::DimensionBuilders;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_numeric::Divisor;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_random_tick::{
    GameTick, RandomPicks, RandomTickTable, Serial, Spread, StreamSeed,
};
use mcrs_minecraft_registries::{CurrentRegistries, Registries};
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_simulation::{Message, Phase, StepAt, TileRun};
use mcrs_minecraft_volume_paletted::PalettedSection;

use crate::block_step::{
    BlockDropRules, BlockRules, BlockSimulation, BlockSimulationConfig, BlockStep, StepScratch,
    receive_cell,
};
use crate::block_turn::{BrokenBlocks, CellWrite, TurnRunner};
use crate::block_update::BroadcastMarks;
use crate::cell_volume::CellVolume;
use crate::random_tick_speed::RandomTickSpeed;
use crate::take_turn::take_turn;
use mcrs_minecraft_engine_bus::{ColumnAudience, GameTime};
use mcrs_minecraft_engine_columns::{ColumnSaveSet, ScheduledTicks};
use mcrs_minecraft_engine_damage::DamageSet;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InertBlocks;

impl BlockBehaviour<WorldKinds> for InertBlocks {}

impl BlockDrops for InertBlocks {
    type Loot = NoBlockLoot;
}

#[derive(Resource, Clone, Copy, Debug)]
pub struct DimensionBlockRules(fn(&mut SubApp));

impl DimensionBlockRules {
    pub fn add_to(self, sub_app: &mut SubApp) {
        (self.0)(sub_app);
    }
}

pub struct BakedDrops<D: BlockDrops> {
    pub drops: D,
    pub loot: D::Loot,
}

pub struct BlockSimulationPlugin<B, D>(PhantomData<fn() -> (B, D)>);

impl<B, D> Default for BlockSimulationPlugin<B, D> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

pub struct BlockBake<B: 'static, D: BlockDrops + 'static> {
    pub rules: fn(&Blocks, &Registries) -> B,
    pub drops: fn(&Blocks, &Registries, &ItemTable) -> BakedDrops<D>,
}

impl BlockTablesPlugin<InertBlocks, InertBlocks> {
    pub const INERT: Self = Self {
        bake: BlockBake {
            rules: |_, _| InertBlocks,
            drops: |_, _, _| BakedDrops {
                drops: InertBlocks,
                loot: NoBlockLoot,
            },
        },
    };
}

pub struct BlockTablesPlugin<B: 'static, D: BlockDrops + 'static> {
    pub bake: BlockBake<B, D>,
}

impl<B, D> Plugin for BlockTablesPlugin<B, D>
where
    B: BlockBehaviour<WorldKinds> + Send + Sync + 'static,
    D: BlockDrops + Send + Sync + 'static,
{
    fn build(&self, app: &mut App) {
        let mut builders = app.world_mut().get_resource_or_init::<DimensionBuilders>();
        builders.share::<Baked<BlockRules<B>>>();
        builders.share::<Baked<RandomTickTable>>();
        builders.share::<Baked<BlockDropRules<D>>>();
        builders.share::<Baked<D::Loot>>();
        app.insert_resource(DimensionBlockRules(|sub_app| {
            sub_app.add_plugins(BlockSimulationPlugin::<B, D>::default());
        }));
    }

    fn finish(&self, app: &mut App) {
        if let Err(missing) = self.bake_tables(app.world_mut()) {
            tracing::error!(
                "the block tables cannot be baked because {missing} is missing; the \
                 registries did not load, or BlockTablesPlugin comes before the plugin that loads \
                 them"
            );
            app.world_mut().write_message(AppExit::error());
        }
    }
}

impl<B, D> BlockTablesPlugin<B, D>
where
    B: BlockBehaviour<WorldKinds> + Send + Sync + 'static,
    D: BlockDrops + Send + Sync + 'static,
{
    fn bake_tables(&self, world: &mut World) -> Result<(), &'static str> {
        let blocks = world.get_resource::<Blocks>().ok_or("Blocks")?;
        let registries = world
            .get_resource::<CurrentRegistries>()
            .ok_or("CurrentRegistries")?;
        let items = world.get_resource::<ItemTable>().ok_or("ItemTable")?;
        let rules = (self.bake.rules)(blocks, registries);
        let drops = (self.bake.drops)(blocks, registries, items);
        let random_ticks = RandomTickTable::new(blocks.states(), |state| rules.random_ticks(state));
        let rules = BlockRules::new(rules, blocks);
        world.insert_resource(Baked::new(random_ticks));
        world.insert_resource(Baked::new(rules));
        world.insert_resource(Baked::new(drops.loot));
        world.insert_resource(Baked::new(BlockDropRules(drops.drops)));
        Ok(())
    }
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BlockSimulationSet;

impl<B, D> Plugin for BlockSimulationPlugin<B, D>
where
    B: BlockBehaviour<WorldKinds> + Send + Sync + 'static,
    D: BlockDrops + Send + Sync + 'static,
{
    fn build(&self, app: &mut App) {
        app.init_resource::<BlockSimulationConfig>();
        app.init_resource::<BlockSimulation>();
        app.init_resource::<RandomTickSpeed>();
        app.init_resource::<ScheduledTicks>();
        app.init_resource::<BroadcastMarks>();
        app.init_resource::<StepScratch>();
        app.init_resource::<BrokenBlocks>();
        let turn = app.world_mut().register_system(take_turn::<B, D>);
        app.insert_resource(TurnRunner(turn));
        app.add_message::<ItemDropped>();
        app.add_observer(drop_broken_blocks);
        app.add_systems(
            FixedUpdate,
            (
                index_random_ticks.run_if(resource_exists_and_changed::<Baked<RandomTickTable>>),
                drop_unrouted_requests
                    .run_if(messages_pending::<BlockSetRequest>.and_then(not(tables_baked::<B>))),
                run_block_simulation::<B, D>.run_if(tables_baked::<B>),
            )
                .chain()
                .in_set(BlockSimulationSet),
        );
        app.configure_sets(
            FixedUpdate,
            BlockSimulationSet
                .in_set(TickSet::WorldWrite)
                .before(DamageSet::Collect)
                .before(ColumnSaveSet),
        );
    }
}

#[derive(SystemParam)]
struct RandomTicking<'w> {
    time: Res<'w, GameTime>,
    speed: Res<'w, RandomTickSpeed>,
    table: Res<'w, Baked<RandomTickTable>>,
    seed: Option<Res<'w, WorldSeed>>,
    tick_state: Option<Res<'w, TickState>>,
    pause: Option<Res<'w, GamePause>>,
}

impl RandomTicking<'_> {
    fn paused(&self) -> bool {
        self.pause.as_deref().is_some_and(|pause| pause.is_paused())
    }

    fn runs_normally(&self) -> bool {
        !self.paused()
            && self
                .tick_state
                .as_deref()
                .copied()
                .is_none_or(TickState::runs_normally)
    }

    fn now(&self) -> GameTick {
        GameTick(self.time.0)
    }

    fn speed(&self) -> u32 {
        if self.runs_normally() {
            self.speed.0
        } else {
            0
        }
    }

    fn stream_seed(&self, dimension: Option<&ResourceKeyBuf<DimensionKey>>) -> StreamSeed {
        let world_seed = self.seed.as_deref().map_or(0, |seed| seed.0);
        let key = dimension.map_or("", |key| key.as_str());
        StreamSeed::new(world_seed.cast_signed(), key)
    }
}

fn tables_baked<B: Send + Sync + 'static>(
    blocks: Option<Res<Blocks>>,
    rules: Option<Res<Baked<BlockRules<B>>>>,
    random_ticks: Option<Res<Baked<RandomTickTable>>>,
) -> bool {
    blocks.is_some() && rules.is_some() && random_ticks.is_some()
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "the broadcast marks allocate only for a section whose blocks change in this tick: the block update entries, and the simulation shard steps that grow their scheduling queues in the simulation crate, and the update entries and the data of a changed block entity move into the outbound packets"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(5))]
fn run_block_simulation<B, D>(
    mut requests: ResMut<Messages<BlockSetRequest>>,
    random: RandomTicking,
    step: BlockStep<B, D>,
) where
    B: BlockBehaviour<WorldKinds> + Send + Sync + 'static,
    D: BlockDrops + Send + Sync + 'static,
{
    let BlockStep {
        mut blocks,
        bodies,
        dims,
        block_entities,
        streams,
        mut kernel,
        rolls,
        mut outlets,
        mut scratch,
    } = step;
    let Ok((dimension, dimension_key, simulation)) = dims.single() else {
        requests.clear();
        return;
    };
    let StepScratch {
        tiles,
        out,
        inbound,
        random_seed,
        random_listing,
        unheard,
    } = &mut *scratch;
    let now = random.now();
    let moment = kernel.simulation.tick(now);
    inbound.clear();
    receive_requests(&mut requests, dimension, now, inbound);
    let Some(view) = blocks.get_mut(dimension) else {
        return;
    };
    let mut stepper = kernel.stepper(CellVolume { view, simulation }, out);
    stepper.activate(now);
    for phase in [Phase::BlockTicks, Phase::FluidTicks] {
        let first = phase == Phase::BlockTicks;
        let inbound = if first { inbound.as_slice() } else { &[] };
        stepper.phase(StepAt { now, phase }, inbound, None, &bodies);
    }

    let spread = PoolSpread(ComputeTaskPool::try_get().map(|pool| &**pool));
    let speed = random.speed();
    let seed = *random_seed.get_or_insert_with(|| random.stream_seed(dimension_key));
    match (stepper.volume.view.random_ticks_mut()).filter(|_| speed != 0) {
        Some(index) => index.draw(|_| true, speed, seed.sections(now), random_listing, &spread),
        None => *random_listing = RandomListing::default(),
    }
    let picks = RandomPicks {
        columns: &random_listing.columns,
        hits: &random_listing.hits,
        speed,
        table: &random.table,
        footprints: &stepper.rules.footprints,
        seed,
    };
    let run = TileRun {
        scratch: tiles,
        spread: &spread,
    };
    stepper.random_step(now, picks, run);

    let streams = streams.get(dimension).ok();
    let sent = if random.paused() {
        0
    } else {
        outlets.marks.mark_client_writes(&stepper.out.writes);
        stepper.broadcast(
            &mut outlets.marks,
            &block_entities,
            streams,
            ColumnAudience::Everyone,
            &mut outlets.changes,
        );
        stepper.out.writes.len()
    };
    if random.runs_normally() {
        let phase = Phase::BlockEvents;
        stepper.phase(StepAt { now, phase }, &[], None, &bodies);
    }
    let (broadcast, unsent) = (stepper.out.writes)
        .split_at_checked(sent)
        .unwrap_or((&[], &stepper.out.writes));
    outlets.marks.mark_client_writes(unsent);
    unheard.mark_silent_writes(broadcast);
    unheard.mark_writes(unsent);
    stepper.broadcast(
        unheard,
        &block_entities,
        streams,
        ColumnAudience::Newcomers,
        &mut outlets.changes,
    );
    stepper.hand_off(moment, &block_entities, streams, &rolls, &mut outlets);
}

fn receive_requests(
    requests: &mut Messages<BlockSetRequest>,
    dimension: Entity,
    now: GameTick,
    inbound: &mut Vec<Message<WorldKinds>>,
) {
    for request in requests.drain() {
        if request.dimension != dimension {
            tracing::warn!(
                target: "voxel_update",
                dimension = ?request.dimension,
                pos = ?request.pos,
                "a block write names another dimension; dropping",
            );
            continue;
        }
        let cell = CellWrite {
            pos: request.pos,
            state: request.new_state,
            kind: WriteKind::Set,
            flags: request.flags,
        };
        receive_cell(inbound, now, &cell, request.recursion_left);
    }
}

fn drop_unrouted_requests(
    mut requests: ResMut<Messages<BlockSetRequest>>,
    mut reported: Local<bool>,
) {
    let dropped = requests.drain().count();
    if dropped > 0 && !*reported {
        *reported = true;
        tracing::warn!(
            target: "voxel_update",
            dropped,
            "block writes arrive before the block definitions and rules are installed; dropping",
        );
    }
}

fn drop_broken_blocks(broken: On<BlockBroken>, mut dropped: MessageWriter<ItemDropped>) {
    dropped.write_batch(broken.drops.iter().cloned());
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::exclusive_system,
        reason = "the observers of simulation tickets and of section despawns write the index, so it must exist before any later command applies"
    )
)]
fn index_random_ticks(world: &mut World) {
    let Some(table) = world.get_resource::<Baked<RandomTickTable>>() else {
        return;
    };
    let mut index = RandomTickIndex::new(table.clone());
    let mut dimensions = world.query::<(&SectionIndex, Option<&SectionSimulation>)>();
    for (section_index, simulation) in dimensions.iter(world) {
        for (pos, _, blocks) in section_index.with_blocks() {
            let random_ticked =
                simulation.is_some_and(|simulation| simulation.is_entity_ticking(pos));
            index.insert(pos, &PalettedSection(&blocks.0.0), random_ticked);
        }
    }
    world.insert_resource(index);
}

const TASKS_PER_THREAD: NonZeroUsize = NonZeroUsize::new(4).unwrap();

#[derive(Clone, Copy, Debug)]
pub struct PoolSpread<'p>(pub Option<&'p TaskPool>);

impl Spread for PoolSpread<'_> {
    fn spread<T: Send, R: Fn(&mut T) + Sync>(&self, items: &mut [T], run: &R) {
        let Some((pool, threads)) = self
            .0
            .and_then(|pool| Some((pool, NonZeroUsize::new(pool.thread_num())?)))
            .filter(|(_, threads)| threads.get() > 1 && items.len() > 1)
        else {
            return Serial.spread(items, run);
        };
        let per_thread = Divisor::<NonZeroUsize>::new(threads).div_ceil(items.len());
        let chunk = Divisor::<NonZeroUsize>::new(TASKS_PER_THREAD).div_ceil(per_thread);
        let mut items = items;
        items.par_chunk_map_mut(pool, chunk, |_, chunk| {
            for item in chunk {
                run(item);
            }
        });
    }
}
