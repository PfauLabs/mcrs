use std::collections::VecDeque;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "bevy", derive(bevy_ecs::resource::Resource))]
pub struct PingLimits {
    pub max_unanswered: usize,
}

impl Default for PingLimits {
    fn default() -> Self {
        Self {
            max_unanswered: 2400,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct SentPing {
    tick: u64,
    at: Duration,
}

#[derive(Clone, Debug, Default)]
pub struct PlayPings {
    limits: PingLimits,
    tick: u64,
    unanswered: VecDeque<SentPing>,
    acknowledged: SentPing,
    previous_tick_wrote: bool,
}

impl PlayPings {
    #[must_use]
    pub fn new(limits: PingLimits) -> Self {
        Self {
            limits,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn tick(&self) -> u64 {
        self.tick
    }

    #[must_use]
    pub fn acknowledged_tick(&self) -> u64 {
        self.acknowledged.tick
    }

    #[must_use]
    pub fn acknowledged_sent_at(&self) -> Duration {
        self.acknowledged.at
    }

    pub fn ping(&mut self, now: Duration) -> Option<i32> {
        (self.newest_tick() != self.tick).then(|| self.send(now))
    }

    pub fn end_tick(&mut self, now: Duration) -> Option<i32> {
        let wrote = self.newest_tick() == self.tick;
        let closing = (self.previous_tick_wrote && !wrote).then(|| self.send(now));
        self.previous_tick_wrote = wrote;
        self.tick = self.tick.saturating_add(1);
        closing
    }

    pub fn answer(&mut self, id: i32) -> bool {
        let Some(index) = self
            .unanswered
            .iter()
            .position(|sent| ping_id(sent.tick) == id)
        else {
            return false;
        };
        if let Some(newest) = self.unanswered.drain(..=index).next_back() {
            self.acknowledged = newest;
        }
        true
    }

    #[must_use]
    pub fn overdue(&self) -> bool {
        self.unanswered.len() > self.limits.max_unanswered
    }

    fn newest_tick(&self) -> u64 {
        self.unanswered.back().unwrap_or(&self.acknowledged).tick
    }

    fn send(&mut self, now: Duration) -> i32 {
        self.unanswered.push_back(SentPing {
            tick: self.tick,
            at: now,
        });
        ping_id(self.tick)
    }
}

fn ping_id(tick: u64) -> i32 {
    (tick as u32).cast_signed()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds(value: u64) -> Duration {
        Duration::from_secs(value)
    }

    fn pinged(limits: PingLimits, ticks: u64) -> PlayPings {
        let mut pings = PlayPings::new(limits);
        assert_eq!(
            pings.ping(seconds(0)),
            None,
            "the first play tick sends no ping"
        );
        assert_eq!(pings.end_tick(seconds(0)), None);
        for tick in 1..=ticks {
            assert_eq!(pings.ping(seconds(tick)), Some(ping_id(tick)));
            assert_eq!(pings.ping(seconds(tick)), None, "one ping for each tick");
            assert_eq!(pings.end_tick(seconds(tick)), None);
        }
        pings
    }

    #[test]
    fn answers_advance_the_acknowledged_tick() {
        let cases: [(&[i32], &[bool], u64); 4] = [
            (&[1, 2], &[true, true], 2),
            (&[3, 1], &[true, false], 3),
            (&[99, 1], &[false, true], 1),
            (&[2, 2, 3], &[true, false, true], 3),
        ];
        for (ids, expected, acknowledged) in cases {
            let mut pings = pinged(PingLimits::default(), 3);
            let answers: Vec<bool> = ids.iter().map(|&id| pings.answer(id)).collect();
            assert_eq!(answers, expected, "{ids:?}");
            assert_eq!(pings.acknowledged_tick(), acknowledged, "{ids:?}");
            assert_eq!(
                pings.acknowledged_sent_at(),
                seconds(acknowledged),
                "{ids:?}"
            );
        }
    }

    #[test]
    fn more_unanswered_pings_than_the_bound_are_overdue() {
        let mut pings = pinged(PingLimits { max_unanswered: 2 }, 2);
        assert!(!pings.overdue());
        assert_eq!(pings.ping(seconds(3)), Some(3));
        assert!(pings.overdue());
        assert!(pings.answer(2), "the second ping waits for an answer");
        assert!(!pings.overdue());
    }
}
