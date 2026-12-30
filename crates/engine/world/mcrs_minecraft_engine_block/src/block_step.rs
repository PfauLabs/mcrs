use bevy_ecs::entity::Entity;
use bevy_ecs::message::MessageWriter;
use bevy_ecs::prelude::{DetectChangesMut, Query, With};
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Commands, If, Res, ResMut, SystemParam};
use mcrs_minecraft_block::block_entity_groups::BlockEntityGroups;
use mcrs_minecraft_block::definition::Blocks;
use mcrs_minecraft_block_behaviour::{BlockBehaviour, BlockFacts, WorldKinds};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_core::Baked;
use mcrs_minecraft_dimension_key::registry_keys::Dimension as DimensionKey;
use mcrs_minecraft_engine_block_update::{
    BlockDrops, BlockDropsRolled, BlockPlaced, DroppingBlock, FallRequest,
};
use mcrs_minecraft_engine_bus::{ColumnAudience, ColumnChange, GameTime, PacketPayload};
use mcrs_minecraft_engine_column_lifecycle::SectionSimulation;
use mcrs_minecraft_engine_column_streams::ColumnStreams;
use mcrs_minecraft_engine_columns::RawBlockEntities;
use mcrs_minecraft_engine_columns::ScheduledTicks;
use mcrs_minecraft_engine_dimension::{Dimension, GameRules};
use mcrs_minecraft_engine_entity_query::NearbyEntities;
use mcrs_minecraft_engine_section::{BlockEntities, RandomListing, WorldViewMut};
use mcrs_minecraft_game_rule_key::game_rule_keys::GameRule;
use mcrs_minecraft_item_stack::ItemStack;
use mcrs_minecraft_protocol::VarInt;
use mcrs_minecraft_protocol_clientbound::clientbound::ClientboundBlockEvent;
use mcrs_minecraft_random::WorldSeed;
use mcrs_minecraft_random_tick::{Footprints, GameTick, RandomPicks, ShardId, Spread, StreamSeed};
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_resource::ResourceKeyBuf;
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_simulation::{
    BlockShard, BreakInput, CellWrite, Env, KernelConfig, PlaceInput, PlaceWrite,
    SectionProperties, SimulatedSections, StepAt, StepError, StepOutput, StepReport, StepState,
    TileRun, TileScratch,
};
use mcrs_minecraft_simulation_queue::{BlockEvent, VanillaOrder};
use mcrs_minecraft_volume::BlockVolume;
use mcrs_voxel::{BlockPos, BlockStateId, ColumnPos, SectionPos};

use crate::block_turn::BlockBreak;
use crate::block_update::{BroadcastMarks, StepBlockEntities};
use crate::cell_volume::CellVolume;

#[derive(Clone, Debug)]
pub struct BlockRules<B> {
    behaviour: B,
    pub(crate) footprints: Footprints,
    facts: BlockFacts<WorldKinds>,
    block_entity_groups: BlockEntityGroups,
}

impl<B: BlockBehaviour<WorldKinds>> BlockRules<B> {
    pub(crate) fn new(behaviour: B, definitions: &Blocks, registries: &Registries) -> Option<Self> {
        let states = || definitions.states();
        Some(Self {
            footprints: Footprints::new(states(), |state| behaviour.reach(state)),
            facts: BlockFacts::bake(definitions)?,
            block_entity_groups: BlockEntityGroups::bake(definitions, registries),
            behaviour,
        })
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct BlockDropRules<D>(pub D);

#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct BlockSimulationConfig {
    pub kernel: KernelConfig,
    pub random_tick_speed: u32,
}

impl Default for BlockSimulationConfig {
    fn default() -> Self {
        Self {
            kernel: KernelConfig::default(),
            random_tick_speed: 3,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Moment {
    pub(crate) now: GameTick,
    turn: u32,
}

impl Moment {
    pub(crate) const fn of_block_tick(now: GameTick) -> Self {
        Self { now, turn: 0 }
    }
}

#[derive(Resource, Default)]
pub(crate) struct BlockSimulation {
    shard: BlockShard<WorldKinds>,
    turn_time: Option<GameTick>,
    turns: u32,
}

impl BlockSimulation {
    fn turn(&mut self, time: i64) -> Moment {
        self.turns = self.turns.wrapping_add(1).max(1);
        Moment {
            now: self.turn_time.unwrap_or(GameTick(time.saturating_sub(1))),
            turn: self.turns,
        }
    }
}

pub(crate) fn enter_tick(time: Res<GameTime>, simulation: ResMut<BlockSimulation>) {
    simulation
        .map_unchanged(|simulation| &mut simulation.turn_time)
        .set_if_neq(Some(GameTick(time.0)));
}

#[derive(Resource, Default)]
pub(crate) struct StepScratch {
    pub(crate) tiles: TileScratch<WorldKinds>,
    pub(crate) out: StepOutput<WorldKinds>,
    pub(crate) random_seed: Option<StreamSeed>,
    pub(crate) random_listing: RandomListing,
    pub(crate) drops: Vec<ItemStack>,
}

#[derive(SystemParam)]
pub(crate) struct Kernel<'w, B: BlockBehaviour<WorldKinds> + Send + Sync + 'static> {
    simulation: ResMut<'w, BlockSimulation>,
    definitions: If<Res<'w, Blocks>>,
    scheduled: ResMut<'w, ScheduledTicks>,
    rules: If<Res<'w, Baked<BlockRules<B>>>>,
    config: Res<'w, BlockSimulationConfig>,
}

impl<B: BlockBehaviour<WorldKinds> + Send + Sync + 'static> Kernel<'_, B> {
    pub(crate) fn turn(&mut self, time: i64) -> Moment {
        self.simulation.turn(time)
    }

    pub(crate) fn stepper<'a, 'v, 'c>(
        &'a mut self,
        volume: CellVolume<'v, 'c>,
        out: &'a mut StepOutput<WorldKinds>,
    ) -> Stepper<'a, 'v, 'c, B> {
        out.clear();
        Stepper {
            volume,
            out,
            shard: &mut self.simulation.shard,
            scheduled: &mut self.scheduled,
            definitions: &self.definitions,
            rules: &self.rules,
            config: self.config.kernel,
        }
    }
}

pub(crate) struct Stepper<'a, 'v, 'c, B> {
    pub(crate) volume: CellVolume<'v, 'c>,
    pub(crate) out: &'a mut StepOutput<WorldKinds>,
    pub(crate) rules: &'a BlockRules<B>,
    shard: &'a mut BlockShard<WorldKinds>,
    scheduled: &'a mut ScheduledTicks,
    pub(crate) definitions: &'a Blocks,
    config: KernelConfig,
}

impl<B: BlockBehaviour<WorldKinds>> Stepper<'_, '_, '_, B> {
    pub(crate) fn activate(&mut self, now: GameTick) {
        let volume = &self.volume;
        self.scheduled.activate(now, |section| {
            volume
                .properties(section)
                .contains(SectionProperties::RUNS_SCHEDULED_TICKS)
        });
    }

    pub(crate) fn phase(&mut self, at: StepAt) {
        let done = env(self.rules, &self.config).step(
            StepState {
                shard: self.shard,
                block_ticks: &mut self.scheduled.block_ticks,
                fluid_ticks: &mut self.scheduled.fluid_ticks,
            },
            at,
            &mut self.volume,
            &[],
            self.out,
        );
        report_input(done);
    }

    pub(crate) fn write(&mut self, now: GameTick, cells: &[CellWrite]) {
        let done = env(self.rules, &self.config).write_cells(
            StepState {
                shard: self.shard,
                block_ticks: &mut self.scheduled.block_ticks,
                fluid_ticks: &mut self.scheduled.fluid_ticks,
            },
            now,
            &mut self.volume,
            cells,
            self.out,
        );
        report_input(done);
    }

    pub(crate) fn place(&mut self, now: GameTick, write: &PlaceWrite, entities: &NearbyEntities) {
        let done = env(self.rules, &self.config).place(
            StepState {
                shard: self.shard,
                block_ticks: &mut self.scheduled.block_ticks,
                fluid_ticks: &mut self.scheduled.fluid_ticks,
            },
            now,
            &mut self.volume,
            PlaceInput { write, entities },
            self.out,
        );
        report_input(done);
    }

    pub(crate) fn break_block(&mut self, now: GameTick, hit: &BlockBreak) {
        let done = env(self.rules, &self.config).break_block(
            StepState {
                shard: self.shard,
                block_ticks: &mut self.scheduled.block_ticks,
                fluid_ticks: &mut self.scheduled.fluid_ticks,
            },
            now,
            &mut self.volume,
            BreakInput {
                pos: hit.pos,
                expected: hit.expected,
            },
            self.out,
        );
        report_input(done);
    }

    pub(crate) fn block_before(&self, pos: BlockPos) -> Option<BlockStateId> {
        match self.out.writes.iter().find(|write| write.pos == pos) {
            Some(write) => Some(write.old),
            None => self.volume.view.block(pos).ok(),
        }
    }

    pub(crate) fn random_step<S: Spread>(
        &mut self,
        now: GameTick,
        picks: RandomPicks,
        run: TileRun<WorldKinds, S>,
    ) {
        env(self.rules, &self.config).random_step(
            StepState {
                shard: self.shard,
                block_ticks: &mut self.scheduled.block_ticks,
                fluid_ticks: &mut self.scheduled.fluid_ticks,
            },
            now,
            &mut self.volume,
            picks,
            self.out,
            run,
        );
    }

    pub(crate) fn block_entities<'b>(
        &'b self,
        block_entities: &'b BlockEntities<'b, 'b>,
    ) -> StepBlockEntities<'b> {
        StepBlockEntities {
            view: &self.volume.view,
            block_entities,
            blocks: self.definitions,
            groups: &self.rules.block_entity_groups,
            writes: &self.out.writes,
        }
    }

    pub(crate) fn hand_off<D: BlockDrops + Send + Sync + 'static>(
        self,
        moment: Moment,
        block_entities: &BlockEntities,
        streams: Option<&ColumnStreams>,
        rolls: &DropRolls<D>,
        outlets: &mut StepOutlets,
        drops: &mut Vec<ItemStack>,
    ) -> StepReport {
        let view = &self.volume.view;
        let report = self.out.report;
        if report.chain_overflows > 0 {
            tracing::warn!(
                target: "block_simulation",
                overflows = report.chain_overflows,
                first = ?report.first_chain_overflow,
                "neighbor update chain limit reached; further updates dropped",
            );
        }
        let entities = StepBlockEntities {
            view,
            block_entities,
            blocks: self.definitions,
            groups: &self.rules.block_entity_groups,
            writes: &self.out.writes,
        };
        outlets
            .marks
            .remove_replaced(&entities, &mut outlets.commands, &mut outlets.kept);
        for write in &self.out.writes {
            let chunk_pos = SectionPos::from(write.pos);
            let Some(chunk) = view.section_entity(chunk_pos) else {
                continue;
            };
            outlets.placed.write(BlockPlaced {
                chunk,
                chunk_pos,
                block_pos: write.pos,
                old_state: write.old,
                new_state: write.new,
                flags: write.flags,
            });
        }
        outlets
            .falls
            .write_batch(self.out.falls.iter().map(|fall| FallRequest {
                pos: fall.pos,
                state: fall.state,
            }));
        if let Some(streams) = streams {
            publish_block_events(&self.out.delivered, streams, &mut outlets.changes);
        }
        for block in self.out.destroyed.iter().filter(|block| block.drops) {
            let dropping = rolls.dropping(block.pos, block.state, None, moment);
            if let Some(rolled) = rolls.roll(&dropping, |pos| view.block(pos).ok(), drops) {
                outlets.dropped.write(rolled);
            }
        }
        report
    }
}

fn env<'a, B>(
    rules: &'a BlockRules<B>,
    config: &'a KernelConfig,
) -> Env<'a, WorldKinds, B, VanillaOrder> {
    Env {
        partition: ShardId(0),
        facts: &rules.facts,
        behaviour: &rules.behaviour,
        policy: &VanillaOrder,
        config,
    }
}

#[derive(SystemParam)]
pub(crate) struct StepOutlets<'w, 's> {
    pub(crate) marks: ResMut<'w, BroadcastMarks>,
    pub(crate) changes: MessageWriter<'w, ColumnChange>,
    pub(crate) commands: Commands<'w, 's>,
    placed: MessageWriter<'w, BlockPlaced>,
    pub(crate) dropped: MessageWriter<'w, BlockDropsRolled>,
    falls: MessageWriter<'w, FallRequest>,
    kept: Query<'w, 's, &'static mut RawBlockEntities>,
}

#[derive(SystemParam)]
pub(crate) struct DropRolls<'w, D: BlockDrops + Send + Sync + 'static> {
    rules: Option<Res<'w, Baked<BlockDropRules<D>>>>,
    game_rules: Res<'w, GameRules>,
    seed: Option<Res<'w, WorldSeed>>,
}

impl<D: BlockDrops + Send + Sync + 'static> DropRolls<'_, D> {
    pub(crate) fn dropping(
        &self,
        at: BlockPos,
        state: BlockStateId,
        breaker: Option<Entity>,
        moment: Moment,
    ) -> DroppingBlock {
        DroppingBlock {
            at,
            state,
            tool: None,
            breaker,
            tick: moment.now.0.cast_unsigned(),
            turn: moment.turn,
            world_seed: self.seed.as_deref().map_or(0, |seed| seed.0),
        }
    }

    pub(crate) fn roll(
        &self,
        block: &DroppingBlock,
        block_at: impl Fn(BlockPos) -> Option<BlockStateId>,
        drops: &mut Vec<ItemStack>,
    ) -> Option<BlockDropsRolled> {
        let on = self.game_rules.is_on(GameRule::BlockDrops);
        let rules = self.rules.as_deref().filter(|_| on)?;
        rules.0.drops(block, block_at, drops);
        Some(BlockDropsRolled {
            at: block.at,
            state: block.state,
            breaker: block.breaker,
            stacks: drops.drain(..).collect(),
        })
    }
}

type SteppedDimension<'a> = (
    Entity,
    Option<&'a ResourceKeyBuf<DimensionKey>>,
    Option<&'a SectionSimulation>,
);

#[derive(SystemParam)]
pub(crate) struct BlockStep<
    'w,
    's,
    B: BlockBehaviour<WorldKinds> + Send + Sync + 'static,
    D: BlockDrops + Send + Sync + 'static,
> {
    pub(crate) blocks: WorldViewMut<'w, 's>,
    pub(crate) dims: Query<'w, 's, SteppedDimension<'static>, With<Dimension>>,
    pub(crate) block_entities: BlockEntities<'w, 's>,
    pub(crate) streams: Query<'w, 's, &'static ColumnStreams>,
    pub(crate) kernel: Kernel<'w, B>,
    pub(crate) rolls: DropRolls<'w, D>,
    pub(crate) outlets: StepOutlets<'w, 's>,
    pub(crate) scratch: ResMut<'w, StepScratch>,
}

fn report_input(result: Result<(), StepError>) {
    if let Err(error) = result {
        tracing::error!(%error, "the block kernel refused its input");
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
