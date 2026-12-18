use crate::body_turn::BodyTurn;
use crate::head_turn::HeadTurn;
use crate::walk::Walk;

pub const HURT_TICKS: u32 = 10;
pub const DEFAULT_SWING_DURATION: u32 = 6;

#[cfg_attr(feature = "bevy", derive(bevy_ecs::component::Component))]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Living {
    pub head_yaw: f32,
    pub previous_head_yaw: f32,
    pub body_yaw: f32,
    pub previous_body_yaw: f32,
    pub head_turn: HeadTurn,
    pub body_turn: BodyTurn,
    pub walk: Walk,
    pub hurt_time: u32,
    pub death_time: u32,
    pub swing_time: u32,
    pub swing_duration: u32,
    pub swing_progress: f32,
    pub previous_swing_progress: f32,
    pub swinging: bool,
    pub swing_offhand: bool,
}

impl Living {
    #[must_use]
    pub fn new(head_yaw: f32) -> Self {
        Self {
            head_yaw,
            previous_head_yaw: head_yaw,
            body_yaw: head_yaw,
            previous_body_yaw: head_yaw,
            ..Self::default()
        }
    }

    pub fn hurt(&mut self) {
        self.hurt_time = HURT_TICKS;
    }

    pub fn swing(&mut self, offhand: bool, duration: u32) {
        let duration = duration.max(1);
        if !self.swinging || self.swing_time >= duration / 2 || self.swing_offhand != offhand {
            if !self.swinging || self.swing_offhand != offhand {
                self.previous_swing_progress = 0.0;
                self.swing_progress = 0.0;
            }
            self.swinging = true;
            self.swing_time = 0;
            self.swing_duration = duration;
            self.swing_offhand = offhand;
        }
    }

    pub fn advance_swing(&mut self) {
        self.previous_swing_progress = self.swing_progress;
        if self.swinging {
            self.swing_time = self.swing_time.saturating_add(1);
            let duration = self.swing_duration.max(1);
            if self.swing_time >= duration {
                self.swing_time = 0;
                self.swinging = false;
                self.swing_progress = 0.0;
            } else {
                self.swing_progress = self.swing_time as f32 / duration as f32;
            }
        } else {
            self.swing_time = 0;
            self.swing_progress = 0.0;
        }
    }

    #[must_use]
    pub fn frame_swing_progress(&self, partial_tick: f32) -> f32 {
        let mut delta = self.swing_progress - self.previous_swing_progress;
        if delta < 0.0 {
            delta += 1.0;
        }
        (self.previous_swing_progress + delta * partial_tick).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swing_advances_over_six_ticks_and_returns_to_zero() {
        let mut living = Living::new(0.0);
        assert_eq!(living.frame_swing_progress(0.5), 0.0);

        living.swing(false, DEFAULT_SWING_DURATION);
        assert!(living.swinging);
        assert!(!living.swing_offhand);

        for tick in 1..=5 {
            living.advance_swing();
            let mid = living.frame_swing_progress(0.5);
            let expected = (tick as f32 - 0.5) / 6.0;
            assert!(
                (mid - expected).abs() < 1e-5,
                "tick {tick}: {mid} != {expected}"
            );
        }

        living.advance_swing();
        assert!(!living.swinging);
        assert!((living.frame_swing_progress(0.5) - (5.5 / 6.0)).abs() < 1e-5);

        living.advance_swing();
        assert_eq!(living.frame_swing_progress(0.5), 0.0);

        living.swing(true, DEFAULT_SWING_DURATION);
        assert!(living.swing_offhand);

        let mut continuous = Living::new(0.0);
        continuous.swing(false, DEFAULT_SWING_DURATION);
        for _ in 0..3 {
            continuous.advance_swing();
        }
        assert!((continuous.swing_progress - 0.5).abs() < 1e-5);
        continuous.swing(false, DEFAULT_SWING_DURATION);
        continuous.advance_swing();
        assert!(
            (continuous.previous_swing_progress - 0.5).abs() < 1e-5,
            "same-hand re-trigger must keep prior progress instead of snapping back to 0"
        );
    }
}
