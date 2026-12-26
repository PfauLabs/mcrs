use std::marker::PhantomData;
use std::mem;
use std::num::NonZeroUsize;
use std::slice;

use bevy_app::{App, AppExit, FixedUpdate, Plugin, SubApp};
use bevy_ecs::entity::Entity;
use bevy_ecs::error::BevyError;
use bevy_ecs::message::{MessageWriter, Messages};
use bevy_ecs::observer::On;
use bevy_ecs::prelude::{Query, With};
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::common_conditions::{not, resource_exists_and_changed};
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemCondition, SystemSet};
use bevy_ecs::system::{Commands, InMut, Local, Res, ResMut, SystemParam};
use bevy_ecs::world::World;
use bevy_tasks::{ComputeTaskPool, ParallelSliceMut, TaskPool};
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_behaviour::{
    BlockBehaviour, KnownStates, WorldFacts, WorldKinds, WriteKind, WriteResult,
};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_dimension_key::registry_keys::Dimension as DimensionKey;
use mcrs_minecraft_engine_block_update::{
    BlockBroken, BlockDrops, BlockPlaced, BlockSetRequest, DroppingBlock, ItemDropped, NoBlockLoot,
};
use mcrs_minecraft_engine_column_lifecycle::SectionSimulation;
use mcrs_minecraft_engine_dimension::{Dimension, GameRules};
use mcrs_minecraft_engine_section::{
    BlockEntities, RandomListing, RandomTickIndex, SectionIndex, WorldView, WorldViewMut,
};
use mcrs_minecraft_engine_tick::{GamePause, TickSet, TickState, messages_pending};
use mcrs_minecraft_engine_world::DimensionBuilders;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_item_table::ItemTable;
use mcrs_minecraft_numeric::Divisor;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundBlockEvent;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_random_tick::{
    BlockUpdateFlags, Footprints, GameTick, RandomPicks, RandomTickTable, Serial, ShardId, Spread,
    StreamSeed, SubTick,
};
use mcrs_minecraft_registries::{CurrentRegistries, Registries};
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_simulation::{
    BlockShard, BlockWrite, Destroyed, Env, KernelConfig, Message, MessageBody, Phase, PhaseInput,
    PlaceWrite, SectionProperties, SimulatedSections, StepAt, StepOutput, StepState, TileRun,
    TileScratch,
};
use mcrs_minecraft_simulation_queue::{BlockEvent, VanillaOrder};
use mcrs_minecraft_volume::BlockVolume;
use mcrs_minecraft_volume_paletted::PalettedSection;
use mcrs_voxel::{BlockPos, ColumnPos, SectionPos};

use crate::block_break::break_block;
use crate::block_turn::{BlockTurn, CellWrite, TurnReport, TurnRunner};
use crate::block_update::{BroadcastMarks, StepBlockEntities, replaces_block};
use crate::cell_volume::CellVolume;
use crate::random_tick_speed::RandomTickSpeed;
use mcrs_minecraft_engine_body_query::LiveBodies;
use mcrs_minecraft_engine_bus::{ColumnAudience, ColumnChange, GameTime, PacketPayload};
use mcrs_minecraft_engine_column_streams::ColumnStreams;
use mcrs_minecraft_engine_columns::{ColumnSaveSet, ScheduledTicks};
use mcrs_minecraft_engine_damage::DamageSet;
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InertBlocks;

impl BlockBehaviour<WorldKinds> for InertBlocks {}

impl BlockDrops for InertBlocks {
    type Loot = NoBlockLoot;
}

#[derive(Clone, Debug)]
pub struct BlockRules<B> {
    behaviour: B,
    footprints: Footprints,
    known: KnownStates,
}

impl<B: BlockBehaviour<WorldKinds>> BlockRules<B> {
    fn new(behaviour: B, definitions: &Blocks) -> Self {
        let states = || definitions.states();
        Self {
            footprints: Footprints::new(states(), |state| behaviour.reach(state)),
            known: KnownStates::of(definitions),
            behaviour,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct BlockDropRules<D>(pub D);

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BlockSimulationConfig(pub KernelConfig);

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
        app.init_resource::<TurnNumber>();
        app.insert_resource(TurnRunner(take_turn::<B, D>));
        app.add_message::<ItemDropped>();
        app.add_observer(drop_broken_blocks::<D>);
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

#[derive(Resource, Default)]
pub struct BlockSimulation {
    shard: BlockShard<WorldKinds>,
}

enum StepTurn {
    Cells(Vec<CellWrite>),
    Place(PlaceWrite),
    Tick,
}

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
struct TurnNumber {
    time: i64,
    number: u32,
}

impl TurnNumber {
    fn advance(&mut self, time: i64) {
        let last = if self.time == time { self.number } else { 0 };
        *self = Self {
            time,
            number: last.saturating_add(1),
        };
    }
}

#[derive(Resource, Default)]
struct StepScratch {
    tiles: TileScratch<WorldKinds>,
    out: StepOutput<WorldKinds>,
    inbound: Vec<Message<WorldKinds>>,
    random_seed: Option<StreamSeed>,
    random_listing: RandomListing,
    drops: Vec<ItemStack>,
    unheard: BroadcastMarks,
}

#[derive(SystemParam)]
struct Kernel<'w, B: BlockBehaviour<WorldKinds> + Send + Sync + 'static> {
    simulation: ResMut<'w, BlockSimulation>,
    scheduled: ResMut<'w, ScheduledTicks>,
    rules: Res<'w, Baked<BlockRules<B>>>,
    random_ticks: Res<'w, Baked<RandomTickTable>>,
    definitions: Res<'w, Blocks>,
    config: Res<'w, BlockSimulationConfig>,
}

#[derive(SystemParam)]
struct RandomTicking<'w> {
    time: Res<'w, GameTime>,
    speed: Res<'w, RandomTickSpeed>,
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

    fn between_ticks(&self) -> GameTick {
        let time = self.time.0;
        GameTick(if self.runs_normally() {
            time.saturating_sub(1)
        } else {
            time
        })
    }

    fn speed(&self) -> u32 {
        if self.runs_normally() {
            self.speed.0
        } else {
            0
        }
    }

    fn world_seed(&self) -> u64 {
        self.seed.as_deref().map_or(0, |seed| seed.0)
    }

    fn stream_seed(&self, dimension: Option<&ResourceKeyBuf<DimensionKey>>) -> StreamSeed {
        let key = dimension.map_or("", |key| key.as_str());
        StreamSeed::new(self.world_seed() as i64, key)
    }

    fn dropping(&self, block: &Destroyed, tick: u64, turn: u32) -> DroppingBlock {
        DroppingBlock {
            at: block.pos,
            state: block.state,
            tool: None,
            breaker: None,
            tick,
            turn,
            world_seed: self.world_seed(),
        }
    }
}

#[derive(SystemParam)]
struct StepOutlets<'w, 's> {
    marks: ResMut<'w, BroadcastMarks>,
    streams: Query<'w, 's, &'static ColumnStreams>,
    changes: MessageWriter<'w, ColumnChange>,
    dropped: DropOutlet<'w>,
    commands: Commands<'w, 's>,
}

#[derive(SystemParam)]
struct DropOutlet<'w> {
    dropped: MessageWriter<'w, ItemDropped>,
    game_rules: Option<Res<'w, GameRules>>,
}

impl DropOutlet<'_> {
    fn write(&mut self, at: BlockPos, stacks: impl Iterator<Item = ItemStack>) {
        let on = self
            .game_rules
            .as_deref()
            .is_none_or(|rules| rules.is_on(GameRule::BlockDrops));
        if on {
            self.dropped
                .write_batch(stacks.map(|stack| ItemDropped { at, stack }));
        }
    }
}

type SteppedDimension<'a> = (
    Entity,
    Option<&'a ResourceKeyBuf<DimensionKey>>,
    Option<&'a SectionSimulation>,
);

fn tables_baked<B: Send + Sync + 'static>(
    blocks: Option<Res<Blocks>>,
    rules: Option<Res<Baked<BlockRules<B>>>>,
    random_ticks: Option<Res<Baked<RandomTickTable>>>,
) -> bool {
    blocks.is_some() && rules.is_some() && random_ticks.is_some()
}

fn take_turn<B, D>(world: &mut World, turn: BlockTurn) -> TurnReport
where
    B: BlockBehaviour<WorldKinds> + Send + Sync + 'static,
    D: BlockDrops + Send + Sync + 'static,
{
    turn_report::<B, D>(world, turn).unwrap_or_else(|error| {
        tracing::error!("a block turn did not run: {error}");
        TurnReport::default()
    })
}

fn turn_report<B, D>(world: &mut World, turn: BlockTurn) -> Result<TurnReport, BevyError>
where
    B: BlockBehaviour<WorldKinds> + Send + Sync + 'static,
    D: BlockDrops + Send + Sync + 'static,
{
    if !world.run_system_cached(tables_baked::<B>)? {
        return Ok(TurnReport::default());
    }
    let time = world.resource::<GameTime>().0;
    world.resource_mut::<TurnNumber>().advance(time);
    let mut step = match turn {
        BlockTurn::Break(hit) => StepTurn::Cells(world.run_system_cached_with(break_block, hit)?),
        BlockTurn::Place(place) => StepTurn::Place(place),
        BlockTurn::Write(cells) => StepTurn::Cells(cells),
    };
    if matches!(&step, StepTurn::Cells(cells) if cells.is_empty()) {
        return Ok(TurnReport::default());
    }
    Ok(world.run_system_cached_with(step_turn::<B, D>, &mut step)?)
}

#[derive(SystemParam)]
struct BlockStep<
    'w,
    's,
    B: BlockBehaviour<WorldKinds> + Send + Sync + 'static,
    D: BlockDrops + Send + Sync + 'static,
> {
    requests: ResMut<'w, Messages<BlockSetRequest>>,
    blocks: WorldViewMut<'w, 's>,
    placed: MessageWriter<'w, BlockPlaced>,
    bodies: LiveBodies<'w, 's>,
    dims: Query<'w, 's, SteppedDimension<'static>, With<Dimension>>,
    block_entities: BlockEntities<'w, 's>,
    kernel: Kernel<'w, B>,
    drop_rules: Option<Res<'w, Baked<BlockDropRules<D>>>>,
    loot: Option<Res<'w, Baked<<D as BlockDrops>::Loot>>>,
    random: RandomTicking<'w>,
    turns: Res<'w, TurnNumber>,
    outlets: StepOutlets<'w, 's>,
    scratch: ResMut<'w, StepScratch>,
}

fn step_turn<B, D>(InMut(turn): InMut<StepTurn>, step: BlockStep<B, D>) -> TurnReport
where
    B: BlockBehaviour<WorldKinds> + Send + Sync + 'static,
    D: BlockDrops + Send + Sync + 'static,
{
    step_blocks(turn, step)
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "the broadcast marks allocate only for a section whose blocks change in this tick: the block update entries, and the simulation shard steps that grow their scheduling queues in the simulation crate, and the update entries and the data of a changed block entity move into the outbound packets"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(5))]
fn run_block_simulation<B, D>(step: BlockStep<B, D>)
where
    B: BlockBehaviour<WorldKinds> + Send + Sync + 'static,
    D: BlockDrops + Send + Sync + 'static,
{
    step_blocks(&StepTurn::Tick, step);
}

#[expect(
    clippy::too_many_lines,
    reason = "the sync point, the four phases and the hand-off of their output are one ordered step"
)]
fn step_blocks<B, D>(turn: &StepTurn, step: BlockStep<B, D>) -> TurnReport
where
    B: BlockBehaviour<WorldKinds> + Send + Sync + 'static,
    D: BlockDrops + Send + Sync + 'static,
{
    let BlockStep {
        mut requests,
        mut blocks,
        mut placed,
        bodies,
        dims,
        block_entities,
        mut kernel,
        drop_rules,
        loot,
        random,
        turns,
        mut outlets,
        mut scratch,
    } = step;
    let ticks = matches!(turn, StepTurn::Tick);
    let Ok((dimension, dimension_key, section_simulation)) = dims.single() else {
        if ticks {
            requests.clear();
        }
        return TurnReport::default();
    };
    let definitions = &*kernel.definitions;
    let (now, turn_number) = if ticks {
        (random.now(), 0)
    } else {
        (random.between_ticks(), turns.number)
    };
    let partition = ShardId(0);
    let shard = &mut kernel.simulation.shard;
    let scratch = &mut *scratch;
    let mut inbound = mem::take(&mut scratch.inbound);
    let mut out = mem::take(&mut scratch.out);

    let mut receive = |body| {
        let order = u32::try_from(inbound.len()).unwrap_or(u32::MAX);
        inbound.push(Message {
            stamp: SubTick::runtime(now, order),
            body,
        });
    };
    let chain_limit = |left: i16| u16::try_from(left).unwrap_or(0);
    let mut places: &[PlaceWrite] = &[];
    match turn {
        StepTurn::Cells(cells) => {
            for cell in cells {
                receive(MessageBody::Set {
                    kind: cell.kind,
                    pos: cell.pos,
                    state: cell.state,
                    flags: cell.flags,
                    limit: chain_limit(BlockSetRequest::RECURSION_LIMIT),
                });
            }
        }
        StepTurn::Place(place) => {
            receive(MessageBody::Place {
                clicked: place.request.clicked,
                index: 0,
                limit: chain_limit(BlockSetRequest::RECURSION_LIMIT),
            });
            places = slice::from_ref(place);
        }
        StepTurn::Tick => {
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
                receive(MessageBody::Set {
                    kind: WriteKind::Set,
                    pos: request.pos,
                    state: request.new_state,
                    flags: request.flags,
                    limit: chain_limit(request.recursion_left),
                });
            }
        }
    }

    let Some(view) = blocks.get_mut(dimension) else {
        inbound.clear();
        scratch.inbound = inbound;
        return TurnReport::default();
    };
    let mut volume = CellVolume {
        view,
        simulation: section_simulation,
    };
    let scheduled = &mut *kernel.scheduled;
    if ticks {
        scheduled.activate(now, |section| {
            volume
                .properties(section)
                .contains(SectionProperties::RUNS_SCHEDULED_TICKS)
        });
    }

    let rules = &**kernel.rules;
    let paused = random.paused();
    let runs_normally = random.runs_normally();
    let speed = random.speed();
    let seed = *scratch
        .random_seed
        .get_or_insert_with(|| random.stream_seed(dimension_key));

    let facts = WorldFacts::new(definitions, &rules.known);
    let config = kernel.config.0;
    let env = Env {
        partition,
        facts: &facts,
        behaviour: &rules.behaviour,
        policy: &VanillaOrder,
        config: &config,
    };
    let phases: &[Phase] = if ticks {
        &[Phase::BlockTicks, Phase::FluidTicks, Phase::BlockEvents]
    } else {
        &[Phase::Ingress]
    };
    let streams = outlets.streams.get(dimension).ok();
    let spread = PoolSpread(ComputeTaskPool::try_get().map(|pool| &**pool));
    let mut broadcast_cut = 0;
    let mut messages = inbound.as_slice();
    for &phase in phases {
        if phase == Phase::BlockEvents {
            match volume.view.random_ticks_mut().filter(|_| speed != 0) {
                Some(index) => index.draw(
                    |_| true,
                    speed,
                    seed.sections(now),
                    &mut scratch.random_listing,
                    &spread,
                ),
                None => scratch.random_listing = RandomListing::default(),
            }
            let picks = RandomPicks {
                columns: &scratch.random_listing.columns,
                hits: &scratch.random_listing.hits,
                speed,
                table: &kernel.random_ticks,
                footprints: &rules.footprints,
                seed,
            };
            mcrs_minecraft_simulation::random_step(
                StepState {
                    shard: &mut *shard,
                    block_ticks: &mut scheduled.block_ticks,
                    fluid_ticks: &mut scheduled.fluid_ticks,
                },
                now,
                &mut volume,
                &env,
                picks,
                &mut out,
                TileRun {
                    scratch: &mut scratch.tiles,
                    spread: &spread,
                },
            );
            if !paused {
                mark_client_writes(&mut outlets.marks, &out.writes);
                let entities = StepBlockEntities {
                    view: &volume.view,
                    block_entities: &block_entities,
                    blocks: definitions,
                    writes: &out.writes,
                };
                outlets.marks.broadcast(
                    &volume.view,
                    streams,
                    ColumnAudience::Everyone,
                    |pos, state| entities.update(pos, state),
                    &mut outlets.changes,
                );
                broadcast_cut = out.writes.len();
            }
            if !runs_normally {
                continue;
            }
        }
        let input = PhaseInput {
            inbound: mem::take(&mut messages),
            places,
            bodies: &bodies,
        };
        let at = StepAt { now, phase };
        if let Err(error) = mcrs_minecraft_simulation::step(
            StepState {
                shard: &mut *shard,
                block_ticks: &mut scheduled.block_ticks,
                fluid_ticks: &mut scheduled.fluid_ticks,
            },
            at,
            &mut volume,
            &env,
            input,
            &mut out,
        ) {
            tracing::error!(%error, ?phase, "the block step refused its input");
        }
    }
    if out.report.chain_overflows > 0 {
        tracing::warn!(
            target: "block_simulation",
            overflows = out.report.chain_overflows,
            first = ?out.report.first_chain_overflow,
            "neighbor update chain limit reached; further updates dropped",
        );
    }
    if !ticks && !paused {
        mark_client_writes(&mut outlets.marks, &out.writes);
        broadcast_cut = out.writes.len();
    }
    let (broadcast, unsent) = out
        .writes
        .split_at_checked(broadcast_cut)
        .unwrap_or((&[], &out.writes));
    mark_client_writes(&mut outlets.marks, unsent);
    let silent = broadcast.iter().filter(|write| !reaches_clients(write));
    for write in silent.chain(unsent) {
        scratch.unheard.mark(write.pos);
    }
    if ticks {
        let entities = StepBlockEntities {
            view: &volume.view,
            block_entities: &block_entities,
            blocks: definitions,
            writes: &out.writes,
        };
        scratch.unheard.broadcast(
            &volume.view,
            streams,
            ColumnAudience::Newcomers,
            |pos, state| entities.update(pos, state),
            &mut outlets.changes,
        );
    }

    for write in out.writes.drain(..) {
        let chunk_pos = SectionPos::from(write.pos);
        let Some(chunk) = volume.view.section_entity(chunk_pos) else {
            continue;
        };
        if replaces_block(definitions, write.old, write.new)
            && let Some((entity, _)) = block_entities.at(chunk, write.pos)
        {
            outlets.commands.entity(entity).try_despawn();
        }
        placed.write(BlockPlaced {
            chunk,
            chunk_pos,
            block_pos: write.pos,
            old_state: write.old,
            new_state: write.new,
            flags: write.flags,
        });
    }
    let report = TurnReport {
        changed: out
            .outcomes
            .iter()
            .filter(|outcome| matches!(outcome.result, WriteResult::Written { changed: true, .. }))
            .fold(0, |changed: u32, _| changed.saturating_add(1)),
    };
    if !out.delivered.is_empty()
        && let Some(streams) = streams
    {
        publish_block_events(&out.delivered, streams, &mut outlets.changes);
    }
    if let (Some(loot), Some(drop_rules)) = (loot.as_deref(), drop_rules.as_deref()) {
        let (loot, drop_rules) = (&**loot, &**drop_rules);
        for block in out.destroyed.iter().filter(|block| block.drops) {
            let dropping = random.dropping(block, now.0.cast_unsigned(), turn_number);
            let view = &volume.view;
            drop_rules.0.drops(
                loot,
                &dropping,
                |pos| view.block(pos).ok(),
                &mut scratch.drops,
            );
            outlets.dropped.write(block.pos, scratch.drops.drain(..));
        }
    }
    out.clear();
    scratch.out = out;
    inbound.clear();
    scratch.inbound = inbound;
    report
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

fn drop_broken_blocks<D: BlockDrops + Send + Sync + 'static>(
    broken: On<BlockBroken>,
    world: WorldView,
    dims: Query<Entity, With<Dimension>>,
    rules: Option<Res<Baked<BlockDropRules<D>>>>,
    loot: Option<Res<Baked<D::Loot>>>,
    random: RandomTicking,
    turns: Res<TurnNumber>,
    mut drops: Local<Vec<ItemStack>>,
    mut dropped: DropOutlet,
) {
    let broken = broken.event();
    let (Some(loot), Some(rules)) = (loot.as_deref(), rules.as_deref()) else {
        return;
    };
    let (loot, rules) = (&**loot, &**rules);
    let Some(view) = dims
        .single()
        .ok()
        .and_then(|dimension| world.get(dimension))
        .filter(|_| broken.drops)
    else {
        return;
    };
    let tick = random.between_ticks().0.cast_unsigned();
    let world_seed = random.world_seed();
    if let Some((at, state)) = broken.other {
        let removed = DroppingBlock {
            at,
            state,
            tool: None,
            breaker: None,
            tick,
            turn: turns.number,
            world_seed,
        };
        let after_hit = |pos| {
            if pos == broken.at {
                Some(broken.left)
            } else {
                view.block(pos).ok()
            }
        };
        rules.0.drops(loot, &removed, after_hit, &mut drops);
        dropped.write(at, drops.drain(..));
    }
    if !broken.harvests {
        return;
    }
    let block = DroppingBlock {
        at: broken.at,
        state: broken.state,
        tool: None,
        breaker: Some(broken.breaker),
        tick,
        turn: turns.number,
        world_seed,
    };
    rules
        .0
        .drops(loot, &block, |pos| view.block(pos).ok(), &mut drops);
    dropped.write(broken.at, drops.drain(..));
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

fn reaches_clients(write: &BlockWrite) -> bool {
    write.flags.contains(BlockUpdateFlags::CLIENTS)
}

fn mark_client_writes(marks: &mut BroadcastMarks, writes: &[BlockWrite]) {
    for write in writes.iter().filter(|write| reaches_clients(write)) {
        marks.mark(write.pos);
    }
}

fn publish_block_events(
    delivered: &[BlockEvent<Id<Block>>],
    streams: &ColumnStreams,
    changes: &mut MessageWriter<ColumnChange>,
) {
    for event in delivered {
        let column = ColumnPos::from(event.pos);
        if !streams.is_subscribed(column) {
            continue;
        }
        changes.write(ColumnChange {
            column,
            payload: PacketPayload::BlockEvent(ClientboundBlockEvent {
                pos: event.pos,
                action: event.a as u8,
                param: event.b as u8,
                block: VarInt(i32::from(event.block.number())),
            }),
            audience: ColumnAudience::Holders {
                except: None,
                near: Some(event.pos),
            },
        });
    }
}
