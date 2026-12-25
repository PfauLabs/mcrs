use std::f64::consts::TAU;

use bevy_math::DVec3;
use mcrs_minecraft_core::Look;

use crate::schedule::Dice;
use mcrs_minecraft_lobby_scenario::Crowd;

const WALK_BLOCKS_PER_TICK: f64 = 0.2;
const TICKS_PER_SECOND: f64 = 20.0;
const TICKS_PER_MINUTE: f64 = 1200.0;
const REPEAT_TICKS: u64 = 20;
const JUMP_SPEED: f64 = 0.42;
const GRAVITY: f64 = 0.08;
const DRAG: f64 = 0.98;
const TURN_TICKS: u64 = 40;

pub(crate) struct Walk {
    dice: Dice,
    ground_y: f64,
    home: DVec3,
    position: DVec3,
    heading: f64,
    rise: f64,
    is_mover: bool,
    ticks: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Step {
    pub(crate) moved_to: Option<DVec3>,
    pub(crate) looked: Option<Look>,
    pub(crate) in_air: bool,
    pub(crate) swings: bool,
    pub(crate) chats: bool,
}

impl Walk {
    pub fn new(crowd: &Crowd, mut dice: Dice) -> Self {
        let angle = dice.unit() * TAU;
        let distance = crowd.spread_blocks * dice.unit().sqrt();
        Self {
            ground_y: 0.0,
            home: DVec3::new(angle.cos(), 0.0, angle.sin()) * distance,
            position: DVec3::ZERO,
            heading: angle,
            rise: 0.0,
            is_mover: dice.happens(crowd.moving_share),
            ticks: 0,
            dice,
        }
    }

    pub(crate) fn placed(&mut self, at: DVec3, is_first: bool) {
        self.position = at;
        self.ground_y = at.y;
        self.rise = 0.0;
        if is_first {
            self.home += at;
        }
    }

    pub(crate) fn step(&mut self, crowd: &Crowd) -> Step {
        self.ticks += 1;
        let before = self.position;
        self.walk(crowd);
        self.fall_or_jump(crowd);
        let looks = self.dice.happens(crowd.looks_per_second / TICKS_PER_SECOND);
        let looked = looks.then(|| Look {
            yaw: (self.dice.unit() * 360.0 - 180.0) as f32,
            pitch: (self.dice.unit() * 60.0 - 30.0) as f32,
        });
        let repeats = self.ticks.is_multiple_of(REPEAT_TICKS);
        Step {
            moved_to: (before != self.position || repeats).then_some(self.position),
            looked,
            in_air: self.position.y > self.ground_y,
            swings: self
                .dice
                .happens(crowd.swings_per_minute / TICKS_PER_MINUTE),
            chats: self.dice.happens(crowd.chats_per_minute / TICKS_PER_MINUTE),
        }
    }

    fn walk(&mut self, crowd: &Crowd) {
        let to_home = self.home - self.position;
        let away = to_home.x.hypot(to_home.z);
        if away > crowd.wander_blocks.max(WALK_BLOCKS_PER_TICK) {
            self.heading = to_home.z.atan2(to_home.x) + (self.dice.unit() - 0.5) * 0.4;
        } else if !self.is_mover || crowd.wander_blocks <= 0.0 {
            return;
        } else if self.ticks.is_multiple_of(TURN_TICKS) {
            self.heading += (self.dice.unit() - 0.5) * 1.6;
        }
        let direction = DVec3::new(self.heading.cos(), 0.0, self.heading.sin());
        self.position += direction * WALK_BLOCKS_PER_TICK;
    }

    fn fall_or_jump(&mut self, crowd: &Crowd) {
        if self.position.y > self.ground_y {
            self.rise = (self.rise - GRAVITY) * DRAG;
        } else if self.dice.happens(crowd.jumps_per_minute / TICKS_PER_MINUTE) {
            self.rise = JUMP_SPEED;
        } else {
            return;
        }
        self.position.y = (self.position.y + self.rise).max(self.ground_y);
    }
}
