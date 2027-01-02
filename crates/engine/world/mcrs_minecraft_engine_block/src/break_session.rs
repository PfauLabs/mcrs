use bevy_ecs::component::Component;
use mcrs_minecraft_block_break::{Dig, Finish};
use mcrs_minecraft_core::Direction;
use mcrs_voxel::{BlockPos, BlockStateId};

#[derive(Component, Debug, Clone, Copy, PartialEq, Default)]
pub struct BreakSession {
    pub(crate) dig: Option<ActiveDig>,
    pub(crate) delayed: Option<DelayedBreak>,
}

impl BreakSession {
    pub(crate) fn is_idle(&self) -> bool {
        self.dig.is_none() && self.delayed.is_none()
    }

    pub(crate) fn start(&mut self, target: DigTarget, face: Direction) -> DigStep {
        if !target.air && target.rate >= 1.0 {
            return DigStep::Instant;
        }
        let dig = Dig::start(target.rate);
        let stage = dig.stage();
        let replaced = self.dig.replace(ActiveDig {
            crack: Crack {
                pos: target.pos,
                dig,
                sent_stage: stage,
            },
            face,
        });
        DigStep::Started {
            stage,
            replaced: replaced.map(|dig| dig.crack.pos),
        }
    }

    pub(crate) fn stop(&mut self, target: DigTarget) -> DigStep {
        let Some(ActiveDig { crack, .. }) = self
            .dig
            .filter(|dig| dig.crack.pos == target.pos && !target.air)
        else {
            return DigStep::Waits;
        };
        match crack.dig.finish(target.rate) {
            Finish::Break => {
                self.dig = None;
                DigStep::Finished
            }
            Finish::DelayedBreak if self.delayed.is_none() => {
                self.dig = None;
                self.delayed = Some(DelayedBreak {
                    crack,
                    state: target.state,
                });
                DigStep::Waits
            }
            Finish::DelayedBreak | Finish::Stay => DigStep::Waits,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct DigTarget {
    pub(crate) pos: BlockPos,
    pub(crate) state: BlockStateId,
    pub(crate) air: bool,
    pub(crate) rate: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DigStep {
    Instant,
    Started {
        stage: u8,
        replaced: Option<BlockPos>,
    },
    Finished,
    Waits,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Crack {
    pub(crate) pos: BlockPos,
    pub(crate) dig: Dig,
    pub(crate) sent_stage: u8,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct ActiveDig {
    pub(crate) crack: Crack,
    pub(crate) face: Direction,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct DelayedBreak {
    pub(crate) crack: Crack,
    pub(crate) state: BlockStateId,
}
