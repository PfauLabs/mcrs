use core::cmp::Ordering;
use core::ops::Range;

use crate::GoalEntry;
use crate::GoalList;
use crate::GoalSpec;
use crate::GoalTicks;
use crate::Interrupt;
use mcrs_minecraft_mob_view::ControlFlags;

pub trait Goals {
    fn can_start(&mut self, goal: usize) -> bool;
    fn can_continue(&mut self, goal: usize) -> bool;
    fn start(&mut self, goal: usize);
    fn stop(&mut self, goal: usize);
    fn tick(&mut self, goal: usize);
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct Selector {
    running: u32,
    holders: [[Option<u8>; ControlFlags::COUNT]; 2],
}

impl Selector {
    pub(crate) const CAPACITY: usize = 32;

    pub(crate) fn evaluate<G: Goals>(
        &mut self,
        entries: &[GoalEntry],
        goals: &mut G,
        disabled: ControlFlags,
    ) {
        let entries = entries.get(..Self::CAPACITY).unwrap_or(entries);
        let targets = entries.partition_point(|entry| entry.goal.spec.list == GoalList::Target);
        for members in [0..targets, targets..entries.len()] {
            self.evaluate_list(entries, goals, disabled, members);
        }
    }

    pub(crate) fn tick_between_evaluations<G: Goals>(&self, entries: &[GoalEntry], goals: &mut G) {
        for (goal, entry) in entries.iter().enumerate() {
            if entry.goal.spec.ticks == GoalTicks::EveryTick && self.is_running(goal) {
                goals.tick(goal);
            }
        }
    }

    fn evaluate_list<G: Goals>(
        &mut self,
        entries: &[GoalEntry],
        goals: &mut G,
        disabled: ControlFlags,
        members: Range<usize>,
    ) {
        self.release_stopped();
        for goal in members.clone() {
            if !self.is_running(goal) {
                continue;
            }
            let Some(spec) = entries.get(goal).map(|entry| entry.goal.spec) else {
                continue;
            };
            if spec.flags.intersects(disabled) || !goals.can_continue(goal) {
                self.stop(goals, goal, spec);
            }
        }
        for goal in members.clone() {
            if self.is_running(goal) || !self.is_examined(entries, goal, disabled) {
                continue;
            }
            let Some(spec) = entries.get(goal).map(|entry| entry.goal.spec) else {
                continue;
            };
            if !goals.can_start(goal) {
                continue;
            }
            for slot in spec.flags.slots() {
                if let Some(holder) = self.holder(spec.list, slot)
                    && self.is_running(holder)
                {
                    self.running &= !(1 << holder);
                    goals.stop(holder);
                }
            }
            self.take(goal, spec);
            goals.start(goal);
        }
        for goal in members.clone() {
            if self.is_running(goal) {
                goals.tick(goal);
            }
        }
    }

    #[must_use]
    pub(crate) fn is_running(&self, goal: usize) -> bool {
        goal < Self::CAPACITY && self.running & (1 << goal) != 0
    }

    fn holder(&self, list: GoalList, slot: usize) -> Option<usize> {
        let holder = self.holders.get(list as usize)?.get(slot)?;
        holder.map(usize::from)
    }

    fn is_examined(&self, entries: &[GoalEntry], goal: usize, disabled: ControlFlags) -> bool {
        let Some(spec) = entries.get(goal).map(|entry| entry.goal.spec) else {
            return false;
        };
        if self.is_running(goal) || spec.flags.intersects(disabled) {
            return false;
        }
        spec.flags
            .slots()
            .all(|slot| match self.holder(spec.list, slot) {
                None => true,
                Some(holder) => entries
                    .get(holder)
                    .map(|entry| entry.goal.spec)
                    .is_some_and(|holder_spec| {
                        holder_spec.interrupt == Interrupt::Permitted
                            && holder_spec.priority > spec.priority
                    }),
            })
    }

    pub(crate) fn insert(&mut self, goal: usize) {
        let below = low_bits(goal);
        self.running = self.running & below | (self.running & !below) << 1;
        self.move_holders(|holder| Some(if holder < goal { holder } else { holder + 1 }));
    }

    pub(crate) fn remove(&mut self, goal: usize) {
        let below = low_bits(goal);
        self.running = self.running & below | (self.running >> 1) & !below;
        self.move_holders(|holder| match holder.cmp(&goal) {
            Ordering::Less => Some(holder),
            Ordering::Equal => None,
            Ordering::Greater => Some(holder - 1),
        });
    }

    fn move_holders(&mut self, moved: impl Fn(usize) -> Option<usize>) {
        for holder in self.holders.as_flattened_mut() {
            *holder = holder
                .and_then(|goal| moved(usize::from(goal)))
                .and_then(|goal| u8::try_from(goal).ok());
        }
    }

    fn release_stopped(&mut self) {
        let running = self.running;
        for holder in self.holders.as_flattened_mut() {
            if holder.is_some_and(|goal| running & (1 << goal) == 0) {
                *holder = None;
            }
        }
    }

    fn take(&mut self, goal: usize, spec: GoalSpec) {
        self.running |= 1 << goal;
        let Ok(index) = u8::try_from(goal) else {
            return;
        };
        for slot in spec.flags.slots() {
            if let Some(holder) = self.holder_mut(spec.list, slot) {
                *holder = Some(index);
            }
        }
    }

    fn holder_mut(&mut self, list: GoalList, slot: usize) -> Option<&mut Option<u8>> {
        self.holders.get_mut(list as usize)?.get_mut(slot)
    }

    fn stop<G: Goals>(&mut self, goals: &mut G, goal: usize, spec: GoalSpec) {
        self.running &= !(1 << goal);
        for slot in spec.flags.slots() {
            if let Some(holder) = self.holder_mut(spec.list, slot)
                && holder.map(usize::from) == Some(goal)
            {
                *holder = None;
            }
        }
        goals.stop(goal);
    }
}

fn low_bits(count: usize) -> u32 {
    u32::try_from(count)
        .ok()
        .and_then(|count| 1_u32.checked_shl(count))
        .map_or(u32::MAX, |bit| bit - 1)
}
