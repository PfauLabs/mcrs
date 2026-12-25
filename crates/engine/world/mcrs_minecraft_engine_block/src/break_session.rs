use bevy_ecs::component::Component;
use mcrs_minecraft_block_break::Dig;
use mcrs_minecraft_core::Direction;
use mcrs_minecraft_engine_bus::GameTime;
use mcrs_voxel::{BlockPos, BlockStateId};

#[derive(Component, Debug, Clone, Copy, PartialEq, Default)]
pub struct BreakSession {
    pub(crate) dig: Option<ActiveDig>,
    pub(crate) delayed: Option<DelayedBreak>,
    pub(crate) ended: Option<DigEnd>,
}

impl BreakSession {
    pub(crate) fn is_idle(&self) -> bool {
        self.dig.is_none() && self.delayed.is_none()
    }

    pub(crate) fn end_dig(&mut self, now: GameTime) -> Option<ActiveDig> {
        let dig = self.dig?;
        self.end_at(dig.crack.pos, now);
        Some(dig)
    }

    pub(crate) fn end_at(&mut self, pos: BlockPos, now: GameTime) {
        self.dig = None;
        self.ended = Some(DigEnd { pos, tick: now });
    }

    pub(crate) fn crack_at(&self, pos: BlockPos, rate: f32, now: GameTime) -> Option<Crack> {
        if let Some(dig) = self.dig {
            return (dig.crack.pos == pos).then_some(dig.crack);
        }
        let ended = self.ended.filter(|ended| ended.pos == pos)?;
        let ticks = u32::try_from(now.0.saturating_sub(ended.tick.0)).ok()?;
        let dig = Dig::after(rate, ticks);
        Some(Crack {
            pos,
            dig,
            sent_stage: dig.stage(),
        })
    }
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
pub(crate) struct DigEnd {
    pub(crate) pos: BlockPos,
    pub(crate) tick: GameTime,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct DelayedBreak {
    pub(crate) crack: Crack,
    pub(crate) state: BlockStateId,
}
