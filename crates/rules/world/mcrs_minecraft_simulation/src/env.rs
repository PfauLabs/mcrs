use core::cell::Cell;

use crate::SimulationVolume;
use crate::cx::{Cx, TileCx, bump};
use crate::message::{CellWrite, Message};
use crate::output::{StepError, StepOutput};
use crate::overlay::OverlaidVolume;
use crate::random_step::{TileRun, TileScratch, precipitation_step};
use crate::region::{Region, colour};
use crate::shard::{BlockShard, BreakInput, KernelConfig, Phase, PlaceInput, StepAt, StepState};
use crate::step::{apply, block_phase, check_owned, event_phase, fluid_phase, ingress, validate};
use crate::tile_task::{TileTask, random_hit, random_pick};
use mcrs_minecraft_block_behaviour::{BlockBehaviour, BlockFacts};
use mcrs_minecraft_collision_query::Occupants;
use mcrs_minecraft_random_tick::{GameTick, RandomPicks, ShardId, Spread};
use mcrs_minecraft_scheduled_tick::Kinds;
use mcrs_minecraft_simulation_queue::{OrderingPolicy, TickQueue};
use mcrs_voxel::SectionPos;

pub struct Env<'a, F, B, P> {
    pub partition: ShardId,
    pub facts: &'a F,
    pub behaviour: &'a B,
    pub policy: &'a P,
    pub config: &'a KernelConfig,
}

impl<'e, F, B, P: OrderingPolicy> Env<'e, F, B, P> {
    fn turn<'a, K: Kinds, V>(
        &self,
        state: StepState<'a, K>,
        volume: &'a mut V,
        out: &'a mut StepOutput<K>,
        now: GameTick,
    ) -> Cx<'a, K, V, F, B>
    where
        'e: 'a,
    {
        let StepState {
            shard,
            block_ticks,
            fluid_ticks,
        } = state;
        shard.chain.reset();
        Cx {
            shard,
            block_ticks,
            fluid_ticks,
            volume,
            out,
            facts: self.facts,
            behaviour: self.behaviour,
            config: self.config,
            now,
            chain_order: self.policy.chain_order(),
            task: None,
        }
    }

    pub fn step<K, V>(
        &self,
        state: StepState<'_, K>,
        at: StepAt,
        volume: &mut V,
        inbound: &[Message<K>],
        out: &mut StepOutput<K>,
    ) -> Result<(), StepError>
    where
        K: Kinds,
        V: SimulationVolume,
        F: BlockFacts<K>,
        B: BlockBehaviour<K>,
    {
        validate(&*volume, inbound)?;
        let mut cx = self.turn(state, volume, out, at.now);
        ingress(&mut cx, inbound);
        match at.phase {
            Phase::Ingress => {}
            Phase::BlockTicks => block_phase(&mut cx, self.policy),
            Phase::FluidTicks => fluid_phase(&mut cx, self.policy),
            Phase::BlockEvents => event_phase(&mut cx),
        }
        Ok(())
    }

    pub fn write_cells<K, V>(
        &self,
        state: StepState<'_, K>,
        now: GameTick,
        volume: &mut V,
        cells: &[CellWrite],
        out: &mut StepOutput<K>,
    ) -> Result<(), StepError>
    where
        K: Kinds,
        V: SimulationVolume,
        F: BlockFacts<K>,
        B: BlockBehaviour<K>,
    {
        for cell in cells {
            check_owned(&*volume, SectionPos::from(cell.pos))?;
        }
        self.turn(state, volume, out, now).write_cells(cells);
        Ok(())
    }

    pub fn place<K, V, O>(
        &self,
        state: StepState<'_, K>,
        now: GameTick,
        volume: &mut V,
        input: PlaceInput<'_, O>,
        out: &mut StepOutput<K>,
    ) -> Result<(), StepError>
    where
        K: Kinds,
        V: SimulationVolume,
        F: BlockFacts<K>,
        B: BlockBehaviour<K>,
        O: Occupants,
    {
        check_owned(&*volume, SectionPos::from(input.write.request.clicked))?;
        self.turn(state, volume, out, now).place(input);
        Ok(())
    }

    pub fn break_block<K, V>(
        &self,
        state: StepState<'_, K>,
        now: GameTick,
        volume: &mut V,
        input: BreakInput,
        out: &mut StepOutput<K>,
    ) -> Result<(), StepError>
    where
        K: Kinds,
        V: SimulationVolume,
        F: BlockFacts<K>,
        B: BlockBehaviour<K>,
    {
        check_owned(&*volume, SectionPos::from(input.pos))?;
        self.turn(state, volume, out, now).break_block(input);
        Ok(())
    }

    pub fn random_step<K, V, S>(
        &self,
        mut state: StepState<'_, K>,
        now: GameTick,
        volume: &mut V,
        picks: RandomPicks<'_>,
        out: &mut StepOutput<K>,
        tiles: TileRun<'_, K, S>,
    ) where
        K: Kinds,
        V: SimulationVolume + Sync,
        F: BlockFacts<K> + Sync,
        B: BlockBehaviour<K>,
        S: Spread,
    {
        let mut cx = self.turn(state.reborrow(), volume, out, now);
        precipitation_step(&mut cx, picks);

        let TileRun { scratch, spread } = tiles;
        let TileScratch { tasks, reruns } = scratch;
        TileTask::plan(tasks, picks.hits);
        for phase in tasks.chunk_by_mut(|a, b| colour(a.tile) == colour(b.tile)) {
            let (world, base, base_block_ticks) = (&*volume, &*state.shard, &*state.block_ticks);
            spread.spread(phase, &|task: &mut TileTask<K>| {
                self.run_tile(task, world, base, base_block_ticks, picks, now);
            });
            for task in phase {
                self.commit_tile(task, state.reborrow(), volume, out, now, reruns);
            }
        }

        reruns.sort_unstable();
        out.report.random_reruns = out
            .report
            .random_reruns
            .saturating_add(u32::try_from(reruns.len()).unwrap_or(u32::MAX));
        let mut cx = self.turn(state, volume, out, now);
        for hit in reruns.iter().filter_map(|&index| picks.hits.get(index)) {
            random_pick(&mut cx, hit.at, &mut hit.random.clone(), picks.table);
        }
        reruns.clear();
    }

    fn run_tile<K, V>(
        &self,
        task: &mut TileTask<K>,
        world: &V,
        base: &BlockShard<K>,
        base_block_ticks: &TickQueue<K::Block>,
        picks: RandomPicks<'_>,
        now: GameTick,
    ) where
        K: Kinds,
        V: SimulationVolume,
        F: BlockFacts<K>,
        B: BlockBehaviour<K>,
    {
        let region = Region::of(task.tile);
        let mut volume = OverlaidVolume {
            world,
            region,
            overlay: &mut task.overlay,
            last: Cell::default(),
        };
        let state = StepState {
            shard: &mut task.shard,
            block_ticks: &mut task.block_ticks,
            fluid_ticks: &mut task.fluid_ticks,
        };
        let mut cx = self.turn(state, &mut volume, &mut task.out, now);
        cx.task = Some(TileCx {
            region,
            base,
            base_block_ticks,
            footprints: picks.footprints,
            overflowed: false,
        });
        for index in task.hits.clone() {
            random_hit(&mut cx, index, picks, &mut task.reruns);
        }
    }

    fn commit_tile<K, V>(
        &self,
        task: &mut TileTask<K>,
        state: StepState<'_, K>,
        volume: &mut V,
        out: &mut StepOutput<K>,
        now: GameTick,
        reruns: &mut Vec<usize>,
    ) where
        K: Kinds,
        V: SimulationVolume,
        F: BlockFacts<K>,
        B: BlockBehaviour<K>,
    {
        for write in &task.out.writes {
            if volume.set_block(write.pos, write.new).is_err() {
                bump(&mut out.report.refused_sets);
            }
        }
        task.overlay.clear();
        out.writes.append(&mut task.out.writes);
        out.destroyed.append(&mut task.out.destroyed);
        out.report.absorb(task.out.report);
        let mut cx = self.turn(state, volume, out, now);
        for mut message in task.out.outbound.drain(..) {
            message.stamp = cx.shard.clock.stamp(now);
            apply(&mut cx, message);
        }
        task.out.clear();
        reruns.append(&mut task.reruns);
    }
}
