use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::error::Error;
use core::fmt;

use crate::AiDelay;
use crate::Decision;
use crate::StageConfig;
use mcrs_minecraft_entity_key::TileKey;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct IssuedDecisions {
    pub tick: u64,
    pub tiles: BTreeMap<TileKey, Vec<Decision>>,
}

impl IssuedDecisions {
    #[must_use]
    pub fn len(&self) -> usize {
        self.tiles.values().map(Vec::len).sum()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tiles.values().all(Vec::is_empty)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DecisionPipeline {
    delay: AiDelay,
    max_lag: u8,
    slots: BTreeMap<u64, Slot>,
}

#[derive(Clone, Debug, PartialEq)]
enum Slot {
    Pending,
    Ready(IssuedDecisions),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Wait {
    pub issue_tick: u64,
}

impl fmt::Display for Wait {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "the decisions of tick {} are not ready",
            self.issue_tick
        )
    }
}

impl Error for Wait {}

impl DecisionPipeline {
    #[must_use]
    pub fn new(config: &StageConfig) -> Self {
        Self {
            delay: config.delay(),
            max_lag: config.max_lag(),
            slots: BTreeMap::new(),
        }
    }

    pub fn issue(&mut self, tick: u64) {
        self.slots.entry(tick).or_insert(Slot::Pending);
    }

    pub fn ready(&mut self, decisions: IssuedDecisions) {
        self.slots.insert(decisions.tick, Slot::Ready(decisions));
    }

    pub fn take_due(&mut self, apply_tick: u64) -> Result<Vec<IssuedDecisions>, Wait> {
        let lag = u64::from(self.delay.ticks());
        let due = match self.delay {
            AiDelay::Fixed(_) => self.fixed_due(apply_tick, lag)?,
            AiDelay::AtLeast(_) => self.ready_due(apply_tick, lag)?,
        };
        let mut taken = Vec::with_capacity(due);
        for _ in 0..due {
            if let Some((_, Slot::Ready(decisions))) = self.slots.pop_first() {
                taken.push(decisions);
            }
        }
        Ok(taken)
    }

    fn fixed_due(&self, apply_tick: u64, lag: u64) -> Result<usize, Wait> {
        let Some(last) = apply_tick.checked_sub(lag) else {
            return Ok(0);
        };
        let mut due = 0;
        for (&tick, slot) in self.slots.range(..=last) {
            if matches!(slot, Slot::Pending) {
                return Err(Wait { issue_tick: tick });
            }
            due += 1;
        }
        Ok(due)
    }

    fn ready_due(&self, apply_tick: u64, lag: u64) -> Result<usize, Wait> {
        let Some(last) = apply_tick.checked_sub(lag) else {
            return Ok(0);
        };
        let max_lag = u64::from(self.max_lag);
        let mut due = 0;
        for (&tick, slot) in self.slots.range(..=last) {
            match slot {
                Slot::Ready(_) => due += 1,
                Slot::Pending if tick.saturating_add(max_lag) <= apply_tick => {
                    return Err(Wait { issue_tick: tick });
                }
                Slot::Pending => break,
            }
        }
        Ok(due)
    }
}
