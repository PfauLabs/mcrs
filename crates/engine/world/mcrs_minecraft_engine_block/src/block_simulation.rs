use std::mem;
use std::num::NonZeroUsize;

use bevy_app::{App, FixedFirst, FixedUpdate, Plugin, PreUpdate, SubApp};
use bevy_ecs::entity::Entity;
use bevy_ecs::message::{MessageReader, MessageWriter};
use bevy_ecs::prelude::{Query, With};
use bevy_ecs::resource::Resource;
use bevy_ecs::schedule::common_conditions::{
    not, on_message, resource_exists, resource_exists_and_changed,
};
use bevy_ecs::schedule::{IntoScheduleConfigs, ScheduleConfigs, SystemCondition, SystemSet};
use bevy_ecs::system::{Commands, Local, Res, ResMut, ScheduleSystem, SystemParam};
use bevy_ecs::world::World;
use bevy_tasks::{ComputeTaskPool, ParallelSliceMut, TaskPool};
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_behaviour::{BlockBehaviour, WorldFacts, WorldKinds};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_core::Versioned;
use mcrs_minecraft_dimension_key::registry_keys::Dimension as DimensionKey;
use mcrs_minecraft_engine_block_update::{
    BlockBroken, BlockDrops, BlockPlaceRequest, BlockPlaced, BlockSetRequest, BlockWriteOutcome,
    DroppingBlock, ItemDropped, NoBlockLoot, RequestKind, WriteAnswerSet, WriteIds,
};
use mcrs_minecraft_engine_column_lifecycle::SectionSimulation;
use mcrs_minecraft_engine_dimension::{Dimension, GameRules};
use mcrs_minecraft_engine_registries::RegistryVersion;
use mcrs_minecraft_engine_section::{
    BlockEntities, RandomListing, RandomTickIndex, SectionIndex, WorldView, WorldViewMut,
};
use mcrs_minecraft_engine_tick::{GamePause, TickSet, TickState};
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

use crate::block_update::{BroadcastMarks, StepBlockEntities, remove_replaced_block_entities};
use crate::cell_volume::CellVolume;
use crate::pending_writes::PendingWritesPlugin;
use crate::random_tick_speed::RandomTickSpeed;
use mcrs_minecraft_body_grid::BodyGrid;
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
    random: RandomTickTable,
    footprints: Footprints,
}

impl<B: BlockBehaviour<WorldKinds>> BlockRules<B> {
    fn new(behaviour: B, definitions: &Blocks) -> Self {
        let states = || definitions.states();
        Self {
            random: RandomTickTable::new(states(), |state| behaviour.random_ticks(state)),
            footprints: Footprints::new(states(), |state| behaviour.reach(state)),
            behaviour,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct BlockDropRules<D>(pub D);

#[derive(Resource, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BlockSimulationConfig(pub KernelConfig);

#[derive(Resource, Clone, Copy, Debug)]
pub struct DimensionBlockRules(pub fn(&mut SubApp));

impl Default for DimensionBlockRules {
    fn default() -> Self {
        Self(|sub_app| {
            sub_app.add_plugins(BlockSimulationPlugin::INERT);
        })
    }
}

pub struct BakedDrops<D: BlockDrops> {
    pub drops: D,
    pub loot: D::Loot,
}

pub struct BlockSimulationPlugin<B: 'static, D: BlockDrops + 'static> {
    pub bake: BlockBake<B, D>,
}

#[derive(Resource)]
pub struct BlockBake<B: 'static, D: BlockDrops + 'static> {
    pub rules: fn(&Blocks, Option<&Registries>) -> B,
    pub drops: fn(&Blocks, &Registries, &ItemTable) -> BakedDrops<D>,
}

impl<B, D: BlockDrops> Clone for BlockBake<B, D> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<B, D: BlockDrops> Copy for BlockBake<B, D> {}

impl BlockSimulationPlugin<InertBlocks, InertBlocks> {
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

pub struct SharedBlockBakePlugin<B: 'static, D: BlockDrops + 'static> {
    pub bake: BlockBake<B, D>,
}

impl<B, D> Plugin for SharedBlockBakePlugin<B, D>
where
    B: BlockBehaviour<WorldKinds> + Send + Sync + 'static,
    D: BlockDrops + Send + Sync + 'static,
{
    fn build(&self, app: &mut App) {
        app.insert_resource(self.bake);
        app.add_systems(PreUpdate, bake_block_tables::<B, D>());
        let mut builders = app.world_mut().get_resource_or_init::<DimensionBuilders>();
        builders.share::<Versioned<BlockRules<B>>>();
        builders.share::<Versioned<BlockDropRules<D>>>();
        builders.share::<Versioned<D::Loot>>();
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
        app.insert_resource(self.bake);
        if !app.is_plugin_added::<PendingWritesPlugin>() {
            app.add_plugins(PendingWritesPlugin);
        }
        app.init_resource::<BlockSimulationConfig>();
        app.init_resource::<BlockSimulation>();
        app.init_resource::<RandomTickSpeed>();
        app.init_resource::<ScheduledTicks>();
        app.init_resource::<BroadcastMarks>();
        app.add_message::<ItemDropped>();
        app.add_message::<BlockBroken>();
        app.add_message::<BlockWriteOutcome>();
        app.add_message::<BlockPlaceRequest>();
        app.init_resource::<WriteIds>();
        app.init_resource::<BodyGrid>();
        app.configure_sets(
            FixedUpdate,
            (WriteAnswerSet::Fill, WriteAnswerSet::Placement).chain(),
        );
        app.add_systems(FixedFirst, bake_block_tables::<B, D>());
        app.add_systems(
            FixedUpdate,
            (
                index_random_ticks::<B>
                    .run_if(resource_exists_and_changed::<Versioned<BlockRules<B>>>),
                drop_unrouted_requests.run_if(
                    on_message::<BlockSetRequest>
                        .or_eager(on_message::<BlockPlaceRequest>)
                        .and_then(not(resource_exists::<Blocks>
                            .and_then(resource_exists::<Versioned<BlockRules<B>>>))),
                ),
                drop_broken_blocks::<D>.run_if(on_message::<BlockBroken>),
                run_block_simulation::<B, D>.run_if(
                    resource_exists::<Blocks>.and_then(resource_exists::<Versioned<BlockRules<B>>>),
                ),
                remove_replaced_block_entities.run_if(on_message::<BlockPlaced>),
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

#[derive(Default)]
struct StepScratch {
    tiles: TileScratch<WorldKinds>,
    out: StepOutput<WorldKinds>,
    inbound: Vec<Message<WorldKinds>>,
    places: Vec<PlaceWrite>,
    random_seed: Option<StreamSeed>,
    random_listing: RandomListing,
    drops: Vec<ItemStack>,
    unheard: BroadcastMarks,
}

#[derive(SystemParam)]
struct Kernel<'w, B: BlockBehaviour<WorldKinds> + Send + Sync + 'static> {
    simulation: ResMut<'w, BlockSimulation>,
    scheduled: ResMut<'w, ScheduledTicks>,
    rules: Res<'w, Versioned<BlockRules<B>>>,
    definitions: Res<'w, Blocks>,
    time: Res<'w, GameTime>,
    config: Res<'w, BlockSimulationConfig>,
}

#[derive(SystemParam)]
struct RandomTicking<'w> {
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
    outcomes: MessageWriter<'w, BlockWriteOutcome>,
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
        mcrs::alloc_in_tick,
        reason = "the broadcast marks allocate only for a section whose blocks change in this tick: the block update entries, and the simulation shard steps that grow their scheduling queues in the simulation crate, and the update entries and the data of a changed block entity move into the outbound packets"
    )
)]
#[cfg_attr(mcrs_lint, mcrs::alloc_sites(5))]
fn run_block_simulation<B, D>(
    mut requests: MessageReader<BlockSetRequest>,
    mut place_requests: MessageReader<BlockPlaceRequest>,
    mut blocks: WorldViewMut,
    mut placed: MessageWriter<BlockPlaced>,
    bodies: Res<BodyGrid>,
    dims: Query<
        (
            Entity,
            Option<&ResourceKeyBuf<DimensionKey>>,
            Option<&SectionSimulation>,
        ),
        With<Dimension>,
    >,
    block_entities: BlockEntities,
    mut kernel: Kernel<B>,
    drop_rules: Option<Res<Versioned<BlockDropRules<D>>>>,
    loot: Option<Res<Versioned<D::Loot>>>,
    random: RandomTicking,
    mut outlets: StepOutlets,
    mut scratch: Local<StepScratch>,
) where
    B: BlockBehaviour<WorldKinds> + Send + Sync + 'static,
    D: BlockDrops + Send + Sync + 'static,
{
    let Ok((dimension, dimension_key, section_simulation)) = dims.single() else {
        requests.clear();
        place_requests.clear();
        return;
    };
    let definitions = &*kernel.definitions;
    let now = GameTick(kernel.time.0);
    let partition = ShardId(0);
    let shard = &mut kernel.simulation.shard;
    let scratch = &mut *scratch;
    let mut inbound = mem::take(&mut scratch.inbound);
    let mut out = mem::take(&mut scratch.out);
    let mut places = mem::take(&mut scratch.places);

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
        let limit = u16::try_from(request.recursion_left).unwrap_or(0);
        let stamp = SubTick::runtime(now, counter);
        counter = counter.saturating_add(1);
        inbound.push(Message {
            stamp,
            body: match request.kind {
                RequestKind::Write(kind) => MessageBody::Set {
                    id: request.id,
                    kind,
                    pos: request.pos,
                    state: request.new_state,
                    flags: request.flags,
                    limit,
                },
                RequestKind::FollowUp { writes } => MessageBody::FollowUp {
                    anchor: request.pos,
                    writes,
                },
            },
        });
    }
    for request in place_requests.read() {
        if request.dimension != dimension {
            tracing::warn!(
                target: "voxel_update",
                dimension = ?request.dimension,
                pos = ?request.request.clicked,
                "a block place names another dimension; dropping",
            );
            continue;
        }
        let Ok(index) = u32::try_from(places.len()) else {
            continue;
        };
        let stamp = SubTick::runtime(now, counter);
        counter = counter.saturating_add(1);
        places.push(PlaceWrite {
            request: request.request,
            placer: request.placer,
            bounds: request.bounds,
        });
        inbound.push(Message {
            stamp,
            body: MessageBody::Place {
                id: request.id,
                clicked: request.request.clicked,
                index,
                limit: u16::try_from(request.recursion_left).unwrap_or(0),
            },
        });
    }

    let Some(view) = blocks.get_mut(dimension) else {
        inbound.clear();
        scratch.inbound = inbound;
        places.clear();
        scratch.places = places;
        return;
    };
    let mut volume = CellVolume {
        view,
        simulation: section_simulation,
    };
    let scheduled = &mut *kernel.scheduled;
    scheduled.activate(now, |section| {
        volume
            .properties(section)
            .contains(SectionProperties::RUNS_SCHEDULED_TICKS)
    });

    let rules = &**kernel.rules.value();
    let paused = random.paused();
    let runs_normally = random.runs_normally();
    let speed = random.speed();
    let seed = *scratch
        .random_seed
        .get_or_insert_with(|| random.stream_seed(dimension_key));

    let facts = WorldFacts::new(definitions);
    let config = kernel.config.0;
    let env = Env {
        partition,
        facts: &facts,
        behaviour: &rules.behaviour,
        policy: &VanillaOrder,
        config: &config,
    };
    let phases = [
        (Phase::BlockTicks, inbound.as_slice(), places.as_slice()),
        (Phase::FluidTicks, [].as_slice(), [].as_slice()),
        (Phase::BlockEvents, [].as_slice(), [].as_slice()),
    ];
    let streams = outlets.streams.get(dimension).ok();
    let spread = PoolSpread(ComputeTaskPool::try_get().map(|pool| &**pool));
    let mut broadcast_cut = 0;
    for (phase, messages, place_writes) in phases {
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
                table: &rules.random,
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
            inbound: messages,
            places: place_writes,
            bodies: &*bodies,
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
    let (broadcast, unsent) = out
        .writes
        .split_at_checked(broadcast_cut)
        .unwrap_or((&[], &out.writes));
    mark_client_writes(&mut outlets.marks, unsent);
    let silent = broadcast.iter().filter(|write| !reaches_clients(write));
    for write in silent.chain(unsent) {
        scratch.unheard.mark(write.pos);
    }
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
    for outcome in out.outcomes.drain(..) {
        outlets.outcomes.write(BlockWriteOutcome {
            dimension,
            id: outcome.id,
            pos: outcome.pos,
            result: outcome.result,
        });
    }
    if !out.delivered.is_empty()
        && let Some(streams) = streams
    {
        publish_block_events(&out.delivered, streams, &mut outlets.changes);
    }
    if let (Some(loot), Some(drop_rules)) = (loot.as_deref(), drop_rules.as_deref()) {
        let (loot, drop_rules) = (&**loot.value(), &**drop_rules.value());
        for block in out.destroyed.iter().filter(|block| block.drops) {
            let dropping = random.dropping(block, kernel.time.0.cast_unsigned());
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
    places.clear();
    scratch.places = places;
}

fn drop_unrouted_requests(
    mut requests: MessageReader<BlockSetRequest>,
    mut place_requests: MessageReader<BlockPlaceRequest>,
    mut reported: Local<bool>,
) {
    let dropped = requests.read().count() + place_requests.read().count();
    if dropped > 0 && !*reported {
        *reported = true;
        tracing::warn!(
            target: "voxel_update",
            dropped,
            "block writes arrive before the block definitions and rules are installed; dropping",
        );
    }
}

fn bake_block_tables<B, D>() -> ScheduleConfigs<ScheduleSystem>
where
    B: BlockBehaviour<WorldKinds> + Send + Sync + 'static,
    D: BlockDrops + Send + Sync + 'static,
{
    (
        rebuild_block_rules::<B, D>.run_if(registries_changed()),
        rebuild_block_drops::<B, D>
            .run_if(registries_changed().or_eager(resource_exists_and_changed::<ItemTable>)),
    )
        .into_configs()
}

fn registries_changed() -> impl SystemCondition<()> {
    resource_exists_and_changed::<Blocks>.or_eager(resource_exists_and_changed::<CurrentRegistries>)
}

fn rebuild_block_rules<B, D>(
    bake: Res<BlockBake<B, D>>,
    blocks: Option<Res<Blocks>>,
    registries: Option<Res<CurrentRegistries>>,
    version: RegistryVersion,
    current: Option<Res<Versioned<BlockRules<B>>>>,
    mut commands: Commands,
) where
    B: BlockBehaviour<WorldKinds> + Send + Sync + 'static,
    D: BlockDrops + Send + Sync + 'static,
{
    let Some(blocks) = blocks else {
        return;
    };
    if version.is_current(current.as_deref()) {
        return;
    }
    let rules = (bake.rules)(&blocks, registries.as_deref().map(|current| &**current));
    commands.insert_resource(version.stamp(BlockRules::new(rules, &blocks)));
}

fn rebuild_block_drops<B, D>(
    bake: Res<BlockBake<B, D>>,
    blocks: Option<Res<Blocks>>,
    registries: Option<Res<CurrentRegistries>>,
    items: Option<Res<ItemTable>>,
    version: RegistryVersion,
    drops: Option<Res<Versioned<BlockDropRules<D>>>>,
    loot: Option<Res<Versioned<D::Loot>>>,
    mut commands: Commands,
) where
    B: Send + Sync + 'static,
    D: BlockDrops + Send + Sync + 'static,
{
    let (Some(blocks), Some(registries), Some(items)) = (blocks, registries, items) else {
        return;
    };
    if version.is_current(drops.as_deref()) && version.is_current(loot.as_deref()) {
        return;
    }
    let baked = (bake.drops)(&blocks, &registries, &items);
    commands.insert_resource(version.stamp(baked.loot));
    commands.insert_resource(version.stamp(BlockDropRules(baked.drops)));
}

fn drop_broken_blocks<D: BlockDrops + Send + Sync + 'static>(
    mut harvests: MessageReader<BlockBroken>,
    world: WorldView,
    dims: Query<Entity, With<Dimension>>,
    rules: Option<Res<Versioned<BlockDropRules<D>>>>,
    loot: Option<Res<Versioned<D::Loot>>>,
    time: Res<GameTime>,
    seed: Option<Res<WorldSeed>>,
    mut drops: Local<Vec<ItemStack>>,
    mut broken_now: Local<Vec<BlockPos>>,
    mut dropped: DropOutlet,
) {
    broken_now.clear();
    let (Some(loot), Some(rules)) = (loot.as_deref(), rules.as_deref()) else {
        harvests.clear();
        return;
    };
    let (loot, rules) = (&**loot.value(), &**rules.value());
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
            rules.0.drops(loot, &removed, after_hit, &mut drops);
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
            .drops(loot, &broken, |pos| view.block(pos).ok(), &mut drops);
        dropped.write(harvest.at, drops.drain(..));
    }
}

#[cfg_attr(
    mcrs_lint,
    expect(
        mcrs::exclusive_system,
        reason = "the observers of simulation tickets and of section despawns write the index, so it must exist before any later command applies"
    )
)]
fn index_random_ticks<B: BlockBehaviour<WorldKinds> + Send + Sync + 'static>(world: &mut World) {
    let Some(rules) = world.get_resource::<Versioned<BlockRules<B>>>() else {
        return;
    };
    let table = rules.value().random.clone();
    if world
        .get_resource::<RandomTickIndex>()
        .is_some_and(|index| *index.table() == table)
    {
        return;
    }
    let mut index = RandomTickIndex::new(table);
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
