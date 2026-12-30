use std::time::Duration;

use rand_core::{Rng, SeedableRng};
use rand_xoshiro::Xoshiro256PlusPlus;

use mcrs_minecraft_lobby_scenario::{Burst, Flow, Scenario};

const LAST_ROW_MS: u64 = 1000;

pub struct Dice(Xoshiro256PlusPlus);

impl Dice {
    pub fn new(seed: u64, stream: Stream, index: usize) -> Self {
        let mixed = seed
            ^ (stream as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (index as u64).wrapping_mul(0xD1B5_4A32_D192_ED03);
        Self(Xoshiro256PlusPlus::seed_from_u64(mixed))
    }

    pub(crate) fn unit(&mut self) -> f64 {
        (self.0.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    pub fn below(&mut self, count: usize) -> usize {
        ((self.unit() * count as f64) as usize).min(count.saturating_sub(1))
    }

    pub(crate) fn happens(&mut self, chance: f64) -> bool {
        self.unit() < chance
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stream {
    Joins = 1,
    Leaves,
    Churn,
    Disconnect,
    Leavers,
    Behaviour,
    Jitter,
    Clients,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Schedule {
    pub joins: Vec<Duration>,
    pub leaves: Vec<Duration>,
    pub length: Duration,
}

pub fn burst(scenario: &Scenario) -> Schedule {
    let mut join_dice = Dice::new(scenario.seed, Stream::Joins, 0);
    match &scenario.burst {
        Burst::Shaped {
            players,
            seconds,
            weights,
        } => shaped(*players, *seconds, weights, &mut join_dice),
        Burst::Batches {
            players,
            seconds,
            size,
        } => batches(*players, *seconds, *size),
        Burst::Recorded(flows) => {
            let mut leave_dice = Dice::new(scenario.seed, Stream::Leaves, 0);
            recorded(flows, &mut join_dice, &mut leave_dice)
        }
    }
}

fn shaped(players: usize, seconds: f64, weights: &[f64], dice: &mut Dice) -> Schedule {
    let total: f64 = weights.iter().sum();
    let slot = seconds / weights.len() as f64;
    let mut joins = Vec::with_capacity(players);
    let mut weight_before = 0.0;
    for (index, weight) in weights.iter().enumerate() {
        weight_before += weight;
        let due = (players as f64 * weight_before / total).round() as usize;
        while joins.len() < due.min(players) {
            joins.push(time(slot * (index as f64 + dice.unit())));
        }
    }
    joins.sort_unstable();
    Schedule {
        joins,
        leaves: Vec::new(),
        length: time(seconds),
    }
}

fn batches(players: usize, seconds: f64, size: usize) -> Schedule {
    let count = players.saturating_sub(1) / size.max(1) + 1;
    let gap = seconds / count as f64;
    Schedule {
        joins: (0..players)
            .map(|player| time(gap * (player / size.max(1)) as f64))
            .collect(),
        leaves: Vec::new(),
        length: time(seconds),
    }
}

fn recorded(flows: &[Flow], join_dice: &mut Dice, leave_dice: &mut Dice) -> Schedule {
    let start = flows.first().map_or(0, |flow| flow.at_ms);
    let last = flows.last().map_or(0, |flow| flow.at_ms) + LAST_ROW_MS;
    let ends = flows.iter().skip(1).map(|flow| flow.at_ms).chain([last]);
    let mut schedule = Schedule::default();
    for (flow, end) in flows.iter().zip(ends) {
        let from = (flow.at_ms - start) as f64 / 1e3;
        let width = end.saturating_sub(flow.at_ms) as f64 / 1e3;
        let spread = |count: usize, dice: &mut Dice, out: &mut Vec<Duration>| {
            out.extend((0..count).map(|_| time(from + width * dice.unit())));
        };
        spread(flow.joins, join_dice, &mut schedule.joins);
        spread(flow.leaves, leave_dice, &mut schedule.leaves);
        schedule.length = time(from + width);
    }
    schedule.joins.sort_unstable();
    schedule.leaves.sort_unstable();
    schedule
}

pub fn evenly_random(count: usize, seconds: f64, dice: &mut Dice) -> Vec<Duration> {
    let mut times: Vec<Duration> = (0..count).map(|_| time(seconds * dice.unit())).collect();
    times.sort_unstable();
    times
}

pub fn time(seconds: f64) -> Duration {
    Duration::from_micros((seconds * 1e6) as u64)
}

pub(crate) fn client_protocols(scenario: &Scenario) -> Vec<i32> {
    let mut dice = Dice::new(scenario.seed, Stream::Clients, 0);
    let total: f64 = scenario.clients.iter().map(|share| share.weight).sum();
    (0..scenario.most_players())
        .map(|_| {
            let mut left = dice.unit() * total;
            let chosen = scenario.clients.iter().find(|share| {
                left -= share.weight;
                left < 0.0
            });
            chosen
                .or(scenario.clients.last())
                .map_or(0, |share| share.protocol)
        })
        .collect()
}
