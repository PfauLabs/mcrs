use std::ops::Range;

use bevy_ecs::resource::Resource;
use mcrs_minecraft_anvil::{ColumnTicks, StoredTick};
use mcrs_minecraft_block_key::block_keys::Block;
use mcrs_minecraft_block_key::fluid_keys::Fluid;
use mcrs_minecraft_random_tick::{GameTick, SubTick};
use mcrs_minecraft_resource_id::Id;
use mcrs_minecraft_scheduled_tick::{Kinds, TickKind};
use mcrs_minecraft_simulation::{BlockShard, StepState};
use mcrs_minecraft_simulation_queue::{SavedTick, SectionTicksRef, TickQueue};
use mcrs_voxel::{ColumnPos, SectionPos};
use rustc_hash::{FxHashMap, FxHashSet};

#[derive(Resource, Default)]
pub struct ScheduledTicks {
    pub(crate) block_ticks: TickQueue<Id<Block>>,
    pub(crate) fluid_ticks: TickQueue<Id<Fluid>>,
    held: FxHashSet<SectionPos>,
    recorded: FxHashMap<ColumnPos, usize>,
}

pub(crate) struct HandedTicks {
    pub(crate) ticks: ColumnTicks,
    pub(crate) changed: bool,
}

impl HandedTicks {
    fn new(block: Taken<Id<Block>>, fluid: Taken<Id<Fluid>>, recorded: Option<usize>) -> Self {
        let active = block.has_active() || fluid.has_active();
        let ticks = ColumnTicks::new(block.into_list(), fluid.into_list());
        let changed = active || recorded_len(&ticks) != recorded.unwrap_or(0);
        Self { ticks, changed }
    }
}

fn recorded_len(ticks: &ColumnTicks) -> usize {
    ticks.block.len().saturating_add(ticks.fluid.len())
}

impl ScheduledTicks {
    pub fn step_state<'a, K>(&'a mut self, shard: &'a mut BlockShard<K>) -> StepState<'a, K>
    where
        K: Kinds<Block = Id<Block>, Fluid = Id<Fluid>>,
    {
        StepState {
            shard,
            block_ticks: &mut self.block_ticks,
            fluid_ticks: &mut self.fluid_ticks,
        }
    }

    pub(crate) fn hold(&mut self, ticks: &ColumnTicks) {
        let Self {
            block_ticks,
            fluid_ticks,
            held,
            recorded,
        } = self;
        hold_list(block_ticks, held, recorded, &ticks.block);
        hold_list(fluid_ticks, held, recorded, &ticks.fluid);
    }

    pub(crate) fn note_recorded(&mut self, column: ColumnPos, ticks: &ColumnTicks) {
        match recorded_len(ticks) {
            0 => self.recorded.remove(&column),
            len => self.recorded.insert(column, len),
        };
    }

    pub fn activate(&mut self, now: GameTick, runs: impl Fn(SectionPos) -> bool) {
        let Self {
            block_ticks,
            fluid_ticks,
            held,
            ..
        } = self;
        held.retain(|section| {
            let section_runs = runs(*section);
            if section_runs {
                block_ticks.activate(*section, now);
                fluid_ticks.activate(*section, now);
            }
            !section_runs
        });
    }

    pub(crate) fn copy_column(
        &self,
        column: ColumnPos,
        rows: Range<i32>,
        now: GameTick,
    ) -> HandedTicks {
        let mut block = Taken::default();
        let mut fluid = Taken::default();
        for y in rows {
            let section = SectionPos::new(column.x, y, column.z);
            if let Some(ticks) = self.block_ticks.section_ticks(section) {
                block.add(ticks, now);
            }
            if let Some(ticks) = self.fluid_ticks.section_ticks(section) {
                fluid.add(ticks, now);
            }
        }
        let recorded = self.recorded.get(&column).copied();
        HandedTicks::new(block, fluid, recorded)
    }

    pub(crate) fn take_column(
        &mut self,
        column: ColumnPos,
        rows: Range<i32>,
        now: GameTick,
    ) -> HandedTicks {
        let mut block = Taken::default();
        let mut fluid = Taken::default();
        for y in rows {
            let section = SectionPos::new(column.x, y, column.z);
            self.held.remove(&section);
            if let Some(ticks) = self.block_ticks.take_section(section) {
                block.add(ticks.as_ref(), now);
            }
            if let Some(ticks) = self.fluid_ticks.take_section(section) {
                fluid.add(ticks.as_ref(), now);
            }
        }
        let recorded = self.recorded.remove(&column);
        HandedTicks::new(block, fluid, recorded)
    }
}

fn hold_list<T: TickKind>(
    queue: &mut TickQueue<T>,
    held: &mut FxHashSet<SectionPos>,
    recorded: &mut FxHashMap<ColumnPos, usize>,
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
        let count = recorded.entry(ColumnPos::from(tick.pos)).or_default();
        *count = count.saturating_add(1);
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

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_random_tick::TickKey;
    use mcrs_minecraft_scheduled_tick::TickUrgency;
    use mcrs_minecraft_simulation_queue::PositionedTick;
    use mcrs_voxel::BlockPos;

    #[test]
    fn a_periodic_copy_reports_a_tick_scheduled_since_the_column_landed() {
        let mut scheduled = ScheduledTicks::default();
        let column = ColumnPos::new(2, 3);
        let pos = BlockPos::new(35, 70, 50);
        let key = TickKey {
            due: GameTick(10),
            priority: TickUrgency::Normal,
            sequence: SubTick::runtime(GameTick(1), 1),
        };
        scheduled.block_ticks.schedule(PositionedTick {
            pos,
            kind: Block::Stone.id(),
            key,
        });

        let copied = scheduled.copy_column(column, 4..5, GameTick(1));
        assert!(
            copied.changed,
            "a scheduled tick is not reported as a change"
        );
        assert_eq!(copied.ticks.block.len(), 1);
        assert!(
            !scheduled.copy_column(column, 0..1, GameTick(1)).changed,
            "a tick in another section marks the column changed"
        );

        scheduled.note_recorded(column, &copied.ticks);
        scheduled
            .block_ticks
            .collect_head(SectionPos::from(pos))
            .expect("the tick runs");
        assert!(
            scheduled.copy_column(column, 4..5, GameTick(20)).changed,
            "the record keeps a tick that ran"
        );
    }

    #[test]
    fn a_held_tick_changes_the_column_only_when_it_leaves_the_queue() {
        let pos = BlockPos::new(35, 70, 50);
        let column = ColumnPos::from(pos);
        let tick = StoredTick::new(pos, Block::Stone.id(), 5, TickUrgency::Normal);
        let mut scheduled = ScheduledTicks::default();
        scheduled.hold(&ColumnTicks::new(vec![tick], Vec::new()));
        assert!(!scheduled.copy_column(column, 4..5, GameTick(1)).changed);
        scheduled.block_ticks.take_section(SectionPos::from(pos));
        assert!(scheduled.copy_column(column, 4..5, GameTick(1)).changed);
    }
}
