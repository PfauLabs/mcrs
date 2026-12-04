use crate::access::{Denied, Volume};
use crate::kinds::Kinds;
use crate::pending_tick::PendingTick;

pub trait ScheduleTicks<K: Kinds>: Volume {
    fn schedule_tick(&mut self, tick: PendingTick<K>) -> Result<(), Denied>;
}
