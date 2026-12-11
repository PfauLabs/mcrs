use crate::kinds::Kinds;
use crate::pending_tick::PendingTick;
use mcrs_minecraft_volume::{Denied, Volume};

pub trait ScheduleTicks<K: Kinds>: Volume {
    fn schedule_tick(&mut self, tick: PendingTick<K>) -> Result<(), Denied>;
}
