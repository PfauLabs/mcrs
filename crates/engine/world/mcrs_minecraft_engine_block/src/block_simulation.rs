use std::mem;

use bevy_app::{App, FixedPostUpdate, FixedUpdate, Last, Plugin, SubApp};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Has, Query, With};
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::common_conditions::{not, on_message, resource_exists};
use bevy_ecs::schedule::{IntoScheduleConfigs, SystemCondition, SystemSet};
use bevy_ecs::system::{Local, Res, ResMut, SystemParam};
use bevy_ecs::world::World;
use bevy_tasks::{ComputeTaskPool, ParallelSliceMut, TaskPool};
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_behaviour::BlockBehaviour;
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_dimension_key::registry_keys::Dimension as DimensionKey;
use mcrs_minecraft_engine_block_update as block_update;
use mcrs_minecraft_engine_block_update::{
    BlockBroken, BlockDrops, BlockPlaced, BlockSetRequest, CellBlockWrite, DroppingBlock,
    ItemDropped, VoxelUpdateSet,
};
use mcrs_minecraft_engine_column_lifecycle as column_lifecycle;
use mcrs_minecraft_engine_column_lifecycle::{BlockTicking, OwnedColumns};
use mcrs_minecraft_engine_dimension::{Dimension, GameRules, WorldSeed};
use mcrs_minecraft_engine_section::{
    EntityTicking, RandomListing, RandomTickIndex, RandomTickIndexPlugin, SectionIndex, WorldView,
    WorldViewMut,
};
use mcrs_minecraft_engine_tick::{GamePause, TickPace, TickSet};
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundBlockEvent;
use mcrs_minecraft_random_tick::{
    BlockUpdateFlags, Footprints, GameTick, RandomPicks, RandomTickTable, Serial, ShardId, Spread,
    StreamSeed, SubTick,
};
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_scheduled_tick::TickKind;
use mcrs_minecraft_simulation::{
    BlockEvent, BlockShard, BlockWrite, ChainLedger, ChainOrigin, Destroyed, Env, KernelConfig,
    Message, MessageBody, PartitionKind, Phase, PhaseInput, SavedTick, SectionProperties,
    SectionTicksRef, SimulatedSections, StepAt, StepOutput, StepState, TickQueue, TileRun,
    TileScratch, VanillaOrder,
};
use mcrs_minecraft_volume::BlockVolume;
use mcrs_minecraft_volume_paletted::PalettedSection;
use mcrs_voxel::{BlockPos, ColumnPos, SectionPos};
use rustc_hash::FxHashSet;

use crate::block_mail::BlockOutbox;
use crate::block_update::{BroadcastMarks, remove_replaced_block_entities};
use crate::cell_volume::CellVolume;
use crate::random_tick_speed::RandomTickSpeed;
use crate::world_kinds::{WorldFacts, WorldKinds};
use mcrs_minecraft_anvil::{ColumnTicks, StoredTick};
use mcrs_minecraft_engine_bus::{ColumnChange, GameTime, PacketPayload};
use mcrs_minecraft_engine_column_streams::ColumnStreams;
use mcrs_minecraft_engine_columns::{
    ColumnTicksAnswer, ColumnTicksAsk, ColumnTicksExchange, LandedTicks, SaveRequest, TickHandoff,
    columns_cooling,
};
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InertBlocks;

impl BlockBehaviour<WorldKinds> for InertBlocks {}

impl BlockDrops for InertBlocks {}

#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct BlockRules<B>(pub B);

#[derive(Resource, Clone, Copy, Debug, Default)]
pub struct BlockDropRules<D>(pub D);

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BlockSimulationConfig(pub KernelConfig);

#[derive(Resource, Clone, Copy, Debug)]
pub struct DimensionBlockRules(pub fn(&mut SubApp));

impl Default for DimensionBlockRules {
    fn default() -> Self {
        Self(|sub_app| {
            sub_app.add_plugins(BlockSimulationPlugin::new(InertBlocks, InertBlocks));
        })
    }
}

pub struct BlockSimulationPlugin<B, D> {
    rules: B,
    drops: D,
}

impl<B, D> BlockSimulationPlugin<B, D> {
    #[must_use]
    pub fn new(rules: B, drops: D) -> Self {
        Self { rules, drops }
    }
}

#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BlockSimulationSet;

impl<B, D> Plugin for BlockSimulationPlugin<B, D>
where
    B: BlockBehaviour<WorldKinds> + Clone + Send + 'static,
    D: BlockDrops + Clone + Send + Sync + 'static,
{
    fn build(&self, app: &mut App) {
        app.insert_resource(BlockRules(self.rules.clone()));
        app.insert_resource(BlockDropRules(self.drops.clone()));
        app.init_resource::<BlockSimulationConfig>();
        app.init_resource::<BlockSimulation>();
        app.init_resource::<RandomTickSpeed>();
        app.init_resource::<LandedTicks>();
        app.init_resource::<BroadcastMarks>();
        app.add_message::<ItemDropped>();
        app.add_message::<BlockBroken>();
        app.add_message::<ColumnTicksAsk>();
        app.add_message::<ColumnTicksAnswer>();
        app.add_plugins(RandomTickIndexPlugin);
        app.add_systems(
            FixedUpdate,
            (
                index_random_ticks::<B>.run_if(
                    resource_exists::<Blocks>.and_then(not(resource_exists::<RandomTickIndex>)),
                ),
                drop_broken_blocks::<D>.run_if(on_message::<BlockBroken>),
                run_block_simulation::<B, D>,
            )
                .chain()
                .in_set(BlockSimulationSet),
        );
        app.configure_sets(FixedUpdate, BlockSimulationSet.in_set(TickSet::WorldWrite));
        app.add_systems(
            FixedUpdate,
            hand_over_column_ticks
                .run_if(columns_cooling)
                .in_set(ColumnTicksExchange::Answer)
                .after(BlockSimulationSet),
        );
        app.add_systems(
            Last,
            hand_over_column_ticks
                .run_if(resource_exists::<SaveRequest>)
                .in_set(ColumnTicksExchange::Answer),
        );
        app.add_systems(
            FixedPostUpdate,
            remove_replaced_block_entities
                .in_set(VoxelUpdateSet::NetworkSync)
                .run_if(on_message::<BlockPlaced>),
        );
    }
}

#[derive(Resource, Default)]
pub struct BlockSimulation {
    shard: BlockShard<WorldKinds>,
    block_ticks: TickQueue<Id<Block>>,
    fluid_ticks: TickQueue<Id<Fluid>>,
    tiles: TileScratch<WorldKinds>,
    out: StepOutput<WorldKinds>,
    inbound: Vec<Message<WorldKinds>>,
    ledgers: Vec<ChainLedger>,
    held: FxHashSet<SectionPos>,
    activated: FxHashSet<ColumnPos>,
    random_table: Option<RandomTickTable>,
    footprints: Footprints,
    random_seed: Option<StreamSeed>,
    random_listing: RandomListing,
    drops: Vec<ItemStack>,
}

impl BlockSimulation {
    pub fn receive(
        &mut self,
        messages: &mut Vec<Message<WorldKinds>>,
        ledgers: &mut Vec<ChainLedger>,
    ) {
        self.inbound.append(messages);
        self.ledgers.append(ledgers);
    }

    fn hold(&mut self, ticks: &ColumnTicks) {
        hold_list(&mut self.block_ticks, &mut self.held, &ticks.block);
        hold_list(&mut self.fluid_ticks, &mut self.held, &ticks.fluid);
    }

    fn activate<V: SimulatedSections>(&mut self, volume: &V, now: GameTick) {
        let Self {
            block_ticks,
            fluid_ticks,
            held,
            activated,
            ..
        } = self;
        held.retain(|section| {
            let runs = volume
                .properties(*section)
                .contains(SectionProperties::RUNS_SCHEDULED_TICKS);
            if runs {
                block_ticks.activate(*section, now);
                fluid_ticks.activate(*section, now);
                activated.insert(ColumnPos::from(*section));
            }
            !runs
        });
    }

    fn copy_column(&self, ask: &ColumnTicksAsk, now: GameTick) -> ColumnTicksAnswer {
        let column = ask.column;
        let mut block = Taken::default();
        let mut fluid = Taken::default();
        for y in ask.rows.clone() {
            let section = SectionPos::new(column.x, y, column.z);
            if let Some(ticks) = self.block_ticks.section_ticks(section) {
                block.add(ticks, now);
            }
            if let Some(ticks) = self.fluid_ticks.section_ticks(section) {
                fluid.add(ticks, now);
            }
        }
        let changed = self.activated.contains(&column) || block.has_active() || fluid.has_active();
        ColumnTicksAnswer {
            entity: ask.entity,
            column,
            ticks: ColumnTicks::new(block.into_list(), fluid.into_list()),
            changed,
        }
    }

    fn take_column(&mut self, ask: &ColumnTicksAsk, now: GameTick) -> ColumnTicksAnswer {
        let column = ask.column;
        let mut block = Taken::default();
        let mut fluid = Taken::default();
        for y in ask.rows.clone() {
            let section = SectionPos::new(column.x, y, column.z);
            self.held.remove(&section);
            if let Some(ticks) = self.block_ticks.take_section(section) {
                block.add(ticks.as_ref(), now);
            }
            if let Some(ticks) = self.fluid_ticks.take_section(section) {
                fluid.add(ticks.as_ref(), now);
            }
        }
        let activated = self.activated.remove(&column);
        let changed = activated || block.has_active() || fluid.has_active();
        ColumnTicksAnswer {
            entity: ask.entity,
            column,
            ticks: ColumnTicks::new(block.into_list(), fluid.into_list()),
            changed,
        }
    }
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "runs only for a column that cools or is saved in this tick: the block and fluid tick lists taken from each section and the ordered tick buffer, and the ticks move into the column store"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(7))]
fn hand_over_column_ticks(
    mut asks: MessageReader<ColumnTicksAsk>,
    mut simulation: ResMut<BlockSimulation>,
    mut answers: MessageWriter<ColumnTicksAnswer>,
    time: Res<GameTime>,
) {
    let now = GameTick(time.0);
    for ask in asks.read() {
        let answer = match ask.handoff {
            TickHandoff::Copy => simulation.copy_column(ask, now),
            TickHandoff::Take => simulation.take_column(ask, now),
        };
        answers.write(answer);
    }
}

fn hold_list<T: TickKind>(
    queue: &mut TickQueue<T>,
    held: &mut FxHashSet<SectionPos>,
    list: &[StoredTick<T>],
) {
    let Ok(count) = u32::try_from(list.len()) else {
        return;
    };
    for (index, tick) in (0..count).zip(list) {
        let Some(sequence) = SubTick::restored(index, count) else {
            continue;
        };
        if queue.contains(tick.pos, tick.kind) {
            continue;
        }
        queue.hold_saved(SavedTick {
            pos: tick.pos,
            kind: tick.kind,
            delay: tick.delay,
            priority: tick.priority,
            sequence,
        });
        held.insert(SectionPos::from(tick.pos));
    }
}

struct Ordered<T> {
    active: bool,
    sequence: SubTick,
    tick: StoredTick<T>,
}

struct Taken<T>(Vec<Ordered<T>>);

impl<T> Default for Taken<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T: TickKind> Taken<T> {
    fn add(&mut self, ticks: SectionTicksRef<'_, T>, now: GameTick) {
        self.0.extend(ticks.held().map(|tick| Ordered {
            active: false,
            sequence: tick.sequence,
            tick: StoredTick::new(tick.pos, tick.kind, tick.delay, tick.priority),
        }));
        self.0.extend(ticks.active().map(|tick| {
            let delay = tick.key.due.0.saturating_sub(now.0);
            Ordered {
                active: true,
                sequence: tick.key.sequence,
                tick: StoredTick::new(
                    tick.pos,
                    tick.kind,
                    delay.clamp(i32::MIN.into(), i32::MAX.into()) as i32,
                    tick.key.priority,
                ),
            }
        }));
    }

    fn has_active(&self) -> bool {
        self.0.iter().any(|ordered| ordered.active)
    }

    fn into_list(mut self) -> Vec<StoredTick<T>> {
        self.0
            .sort_by_key(|ordered| (ordered.active, ordered.sequence));
        self.0.into_iter().map(|ordered| ordered.tick).collect()
    }
}

#[derive(SystemParam)]
struct CellLinks<'w> {
    owned: Option<Res<'w, OwnedColumns>>,
    outbox: Option<ResMut<'w, BlockOutbox>>,
}

#[derive(SystemParam)]
struct Kernel<'w, B: BlockBehaviour<WorldKinds> + Send + 'static> {
    simulation: ResMut<'w, BlockSimulation>,
    landed: ResMut<'w, LandedTicks>,
    rules: Res<'w, BlockRules<B>>,
    definitions: Option<Res<'w, Blocks>>,
    time: Res<'w, GameTime>,
    config: Res<'w, BlockSimulationConfig>,
}

#[derive(SystemParam)]
struct RandomTicking<'w> {
    speed: Res<'w, RandomTickSpeed>,
    seed: Option<Res<'w, WorldSeed>>,
    pace: Option<Res<'w, TickPace>>,
    pause: Option<Res<'w, GamePause>>,
}

impl RandomTicking<'_> {
    fn paused(&self) -> bool {
        self.pause.as_deref().is_some_and(|pause| pause.is_paused())
    }

    fn runs_normally(&self) -> bool {
        !self.paused() && self.pace.as_deref().is_none_or(TickPace::runs_normally)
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

    fn dropping(&self, block: &Destroyed, tick: u64) -> DroppingBlock {
        DroppingBlock {
            at: block.pos,
            state: block.state,
            tool: None,
            breaker: None,
            tick,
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

#[expect(
    clippy::too_many_lines,
    reason = "the sync point, the four phases and the hand-off of their output are one ordered step"
)]
#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::ungated_system,
        reason = "advances the scheduled and random block ticks of every loaded column each tick"
    )
)]
#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::alloc_in_tick,
        reason = "the broadcast marks allocate only for a section whose blocks change in this tick: the block update entries, and the simulation shard steps that grow their scheduling queues in the simulation crate, and the update entries move into the outbound packet"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(4))]
fn run_block_simulation<B, D>(
    mut requests: MessageReader<BlockSetRequest>,
    mut blocks: WorldViewMut,
    mut placed: MessageWriter<BlockPlaced>,
    ticking: Query<(), With<BlockTicking>>,
    dims: Query<(Entity, Option<&ResourceKeyBuf<DimensionKey>>), With<Dimension>>,
    mut links: CellLinks,
    mut kernel: Kernel<B>,
    drop_rules: Res<BlockDropRules<D>>,
    random: RandomTicking,
    mut outlets: StepOutlets,
) where
    B: BlockBehaviour<WorldKinds> + Send + 'static,
    D: BlockDrops + Send + Sync + 'static,
{
    let owned = links.owned.as_deref();
    let Ok((dimension, dimension_key)) = dims.single() else {
        requests.clear();
        return;
    };
    let Some(definitions) = kernel.definitions.as_deref() else {
        for request in requests.read() {
            block_update::apply_write(
                &mut blocks,
                &mut placed,
                request.dimension,
                cell_write(request),
            );
            if request.flags.contains(BlockUpdateFlags::CLIENTS) {
                outlets.marks.mark(request.pos);
            }
        }
        if !random.paused()
            && let Some(view) = blocks.get_mut(dimension)
        {
            let streams = outlets.streams.get(dimension).ok();
            outlets
                .marks
                .broadcast(&view, streams, &mut outlets.changes);
        }
        return;
    };
    let now = GameTick(kernel.time.0);
    let partition = ShardId(owned.map_or(0, |owned| owned.index().0));
    let simulation = &mut *kernel.simulation;
    let mut inbound = mem::take(&mut simulation.inbound);
    let mut ledgers = mem::take(&mut simulation.ledgers);
    let mut out = mem::take(&mut simulation.out);

    let mut counter: u32 = 0;
    for request in requests.read() {
        if request.dimension != dimension {
            tracing::warn!(
                target: "voxel_update",
                dimension = ?request.dimension,
                pos = ?request.pos,
                "a block write names another dimension; dropping",
            );
            continue;
        }
        if !column_lifecycle::owns(owned, ColumnPos::from(request.pos)) {
            if let Some(outbox) = links.outbox.as_mut() {
                outbox.0.writes.push(cell_write(request));
            }
            continue;
        }
        let stamp = SubTick::runtime(now, counter);
        counter = counter.saturating_add(1);
        inbound.push(Message {
            stamp,
            origin: ChainOrigin { stamp, partition },
            body: MessageBody::Set {
                pos: request.pos,
                state: request.new_state,
                flags: request.flags,
                limit: u16::try_from(request.recursion_left).unwrap_or(0),
            },
        });
    }

    let Some(view) = blocks.get_mut(dimension) else {
        return;
    };
    let mut volume = CellVolume {
        view,
        owned,
        ticking: &ticking,
    };
    for landed in kernel.landed.0.drain(..) {
        if column_lifecycle::owns(owned, landed.column) {
            simulation.hold(&landed.ticks);
        }
    }
    simulation.activate(&volume, now);

    let rules = &kernel.rules.0;
    let table = simulation.random_table.get_or_insert_default();
    let paused = random.paused();
    let runs_normally = random.runs_normally();
    let speed = random.speed();
    let seed = *simulation
        .random_seed
        .get_or_insert_with(|| random.stream_seed(dimension_key));

    let facts = WorldFacts::new(definitions);
    let config = kernel.config.0;
    let env = Env {
        partition,
        facts: &facts,
        behaviour: rules,
        policy: &VanillaOrder,
        kind: PartitionKind::Shard,
        config: &config,
    };
    let phases = [
        (Phase::BlockTicks, inbound.as_slice(), ledgers.as_slice()),
        (Phase::FluidTicks, [].as_slice(), [].as_slice()),
        (Phase::BlockEvents, [].as_slice(), [].as_slice()),
    ];
    let streams = outlets.streams.get(dimension).ok();
    let spread = PoolSpread(ComputeTaskPool::try_get().map(|pool| &**pool));
    let mut broadcast_cut = 0;
    for (phase, messages, chains) in phases {
        if phase == Phase::BlockEvents {
            match volume.view.random_ticks_mut().filter(|_| speed != 0) {
                Some(index) => index.draw(
                    |column| column_lifecycle::owns(owned, column),
                    speed,
                    seed.sections(now),
                    &mut simulation.random_listing,
                    &spread,
                ),
                None => simulation.random_listing = RandomListing::default(),
            }
            let picks = RandomPicks {
                columns: &simulation.random_listing.columns,
                hits: &simulation.random_listing.hits,
                speed,
                table,
                footprints: &simulation.footprints,
                seed,
            };
            mcrs_minecraft_simulation::random_step(
                StepState {
                    shard: &mut simulation.shard,
                    block_ticks: &mut simulation.block_ticks,
                    fluid_ticks: &mut simulation.fluid_ticks,
                },
                now,
                &mut volume,
                &env,
                picks,
                &mut out,
                TileRun {
                    scratch: &mut simulation.tiles,
                    spread: &spread,
                },
            );
            mark_client_writes(&mut outlets.marks, &out.writes);
            if !paused {
                outlets
                    .marks
                    .broadcast(&volume.view, streams, &mut outlets.changes);
            }
            broadcast_cut = out.writes.len();
            if !runs_normally {
                continue;
            }
        }
        let input = PhaseInput {
            inbound: messages,
            ledgers: chains,
        };
        let at = StepAt { now, phase };
        if let Err(error) = mcrs_minecraft_simulation::step(
            StepState {
                shard: &mut simulation.shard,
                block_ticks: &mut simulation.block_ticks,
                fluid_ticks: &mut simulation.fluid_ticks,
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
    mark_client_writes(
        &mut outlets.marks,
        out.writes.get(broadcast_cut..).unwrap_or_default(),
    );

    for write in out.writes.drain(..) {
        let chunk_pos = SectionPos::from(write.pos);
        let Some(chunk) = volume.view.section_entity(chunk_pos) else {
            continue;
        };
        placed.write(BlockPlaced {
            chunk,
            chunk_pos,
            block_pos: write.pos,
            old_state: write.old,
            new_state: write.new,
            flags: write.flags,
        });
    }
    if !out.delivered.is_empty()
        && let Some(streams) = streams
    {
        publish_block_events(&out.delivered, streams, &mut outlets.changes);
    }
    for block in out.destroyed.iter().filter(|block| block.drops) {
        let dropping = random.dropping(block, kernel.time.0.cast_unsigned());
        let view = &volume.view;
        drop_rules
            .0
            .drops(&dropping, |pos| view.block(pos).ok(), &mut simulation.drops);
        outlets.dropped.write(block.pos, simulation.drops.drain(..));
    }
    if let Some(outbox) = links.outbox.as_mut() {
        outbox.0.messages.append(&mut out.outbound);
        outbox.0.ledgers.append(&mut out.chains);
    }
    out.clear();
    simulation.out = out;
    inbound.clear();
    simulation.inbound = inbound;
    ledgers.clear();
    simulation.ledgers = ledgers;
}

fn drop_broken_blocks<D: BlockDrops + Send + Sync + 'static>(
    mut harvests: MessageReader<BlockBroken>,
    world: WorldView,
    dims: Query<Entity, With<Dimension>>,
    rules: Res<BlockDropRules<D>>,
    time: Res<GameTime>,
    seed: Option<Res<WorldSeed>>,
    mut drops: Local<Vec<ItemStack>>,
    mut broken_now: Local<Vec<BlockPos>>,
    mut dropped: DropOutlet,
) {
    broken_now.clear();
    let Some(view) = dims
        .single()
        .ok()
        .and_then(|dimension| world.get(dimension))
    else {
        harvests.clear();
        return;
    };
    let tick = time.0.cast_unsigned();
    let world_seed = seed.as_deref().map_or(0, |seed| seed.0);
    for harvest in harvests.read() {
        let parts = [Some(harvest.at), harvest.other.map(|(at, _)| at)];
        if parts.iter().flatten().any(|at| broken_now.contains(at)) {
            continue;
        }
        broken_now.extend(parts.into_iter().flatten());
        if let Some((at, state)) = harvest.other {
            let removed = DroppingBlock {
                at,
                state,
                tool: None,
                breaker: None,
                tick,
                world_seed,
            };
            let after_hit = |pos| {
                if pos == harvest.at {
                    Some(harvest.left)
                } else {
                    view.block(pos).ok()
                }
            };
            rules.0.drops(&removed, after_hit, &mut drops);
            dropped.write(at, drops.drain(..));
        }
        if !harvest.harvests {
            continue;
        }
        let broken = DroppingBlock {
            at: harvest.at,
            state: harvest.state,
            tool: None,
            breaker: Some(harvest.breaker),
            tick,
            world_seed,
        };
        rules
            .0
            .drops(&broken, |pos| view.block(pos).ok(), &mut drops);
        dropped.write(harvest.at, drops.drain(..));
    }
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::missed_set_if_neq,
        reason = "runs once, because its run condition stops it as soon as the index exists"
    )
)]
#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::exclusive_system,
        reason = "the observers of `EntityTicking` and of section despawns read the index, so it must exist before any later command applies"
    )
)]
fn index_random_ticks<B: BlockBehaviour<WorldKinds> + Send + Sync + 'static>(world: &mut World) {
    let (Some(definitions), Some(rules)) = (
        world.get_resource::<Blocks>(),
        world.get_resource::<BlockRules<B>>(),
    ) else {
        return;
    };
    let rules = &rules.0;
    let table = RandomTickTable::new(definitions.states(), |state| rules.random_ticks(state));
    let footprints = Footprints::new(definitions.states(), |state| rules.reach(state));
    let mut index = RandomTickIndex::new(table.clone());
    let mut dimensions = world.query::<&SectionIndex>();
    let mut ticking = world.query::<Has<EntityTicking>>();
    for section_index in dimensions.iter(world) {
        for (pos, entity, blocks) in section_index.loaded() {
            let random_ticked = ticking.get(world, entity).unwrap_or(false);
            index.insert(pos, &PalettedSection(&blocks.0.0), random_ticked);
        }
    }
    world.insert_resource(index);
    let mut simulation = world.resource_mut::<BlockSimulation>();
    simulation.random_table = Some(table);
    simulation.footprints = footprints;
}

#[derive(Clone, Copy, Debug)]
pub struct PoolSpread<'p>(pub Option<&'p TaskPool>);

impl Spread for PoolSpread<'_> {
    fn spread<T: Send, R: Fn(&mut T) + Sync>(&self, items: &mut [T], run: &R) {
        let Some(pool) = self
            .0
            .filter(|pool| pool.thread_num() > 1 && items.len() > 1)
        else {
            return Serial.spread(items, run);
        };
        let chunk = items.len().div_ceil(pool.thread_num() * 4);
        let mut items = items;
        items.par_chunk_map_mut(pool, chunk, |_, chunk| {
            for item in chunk {
                run(item);
            }
        });
    }
}

fn mark_client_writes(marks: &mut BroadcastMarks, writes: &[BlockWrite]) {
    for write in writes {
        if write.flags.contains(BlockUpdateFlags::CLIENTS) {
            marks.mark(write.pos);
        }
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
            except: None,
        });
    }
}

fn cell_write(request: &BlockSetRequest) -> CellBlockWrite {
    CellBlockWrite {
        pos: request.pos,
        new_state: request.new_state,
        flags: request.flags,
        recursion_left: request.recursion_left,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_block_key::block_keys::Block;
    use mcrs_minecraft_random_tick::{SubTick, TickKey};
    use mcrs_minecraft_scheduled_tick::TickUrgency;
    use mcrs_minecraft_simulation::PositionedTick;
    use mcrs_voxel::BlockPos;

    #[test]
    fn a_periodic_copy_reports_a_tick_scheduled_since_the_column_landed() {
        let mut simulation = BlockSimulation::default();
        let column = ColumnPos::new(2, 3);
        let pos = BlockPos::new(35, 70, 50);
        let key = TickKey {
            due: GameTick(10),
            priority: TickUrgency::Normal,
            sequence: SubTick::runtime(GameTick(1), 1),
        };
        simulation.block_ticks.schedule(PositionedTick {
            pos,
            kind: Block::Stone.id(),
            key,
        });

        let ask = |rows| ColumnTicksAsk {
            column,
            entity: Entity::PLACEHOLDER,
            rows,
            handoff: TickHandoff::Copy,
        };
        let copied = simulation.copy_column(&ask(4..5), GameTick(1));
        assert!(
            copied.changed,
            "a scheduled tick is not reported as a change"
        );
        assert_eq!(copied.ticks.block.len(), 1);
        assert!(
            !simulation.copy_column(&ask(0..1), GameTick(1)).changed,
            "a tick in another section marks the column changed"
        );
    }
}
