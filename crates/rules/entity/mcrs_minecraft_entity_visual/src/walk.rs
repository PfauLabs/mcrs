use mcrs_minecraft_entity_kind::WalkTargetFactor;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;
use mcrs_minecraft_numeric::Ticked;
use mcrs_minecraft_pose::Pose;

const WALK_SMOOTHING: f32 = 0.4;
const HURT_WALK_SPEED: f32 = 1.5;
pub(crate) const BABY_WALK_SCALE: f32 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Walk {
    pub speed: Ticked<f32>,
    pub position: f32,
    pub scale: f32,
}

impl Default for Walk {
    fn default() -> Self {
        Self {
            speed: Ticked::default(),
            position: 0.0,
            scale: 1.0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WalkFrame {
    pub position: f32,
    pub speed: f32,
}

impl Walk {
    pub fn advance(&mut self, target: f32, scale: f32) {
        let current = self.speed.current;
        self.speed
            .advance(current + (target - current) * WALK_SMOOTHING);
        self.position += self.speed.current;
        self.scale = scale;
    }

    pub(crate) fn stop(&mut self) {
        self.speed = Ticked::default();
        self.position = 0.0;
    }

    pub fn hurt(&mut self) {
        self.speed.current = HURT_WALK_SPEED;
    }

    #[must_use]
    pub fn frame(&self, partial_tick: f32) -> WalkFrame {
        WalkFrame {
            position: (self.position - self.speed.current * (1.0 - partial_tick)) * self.scale,
            speed: self.speed.at(partial_tick).min(1.0),
        }
    }
}

#[must_use]
pub(crate) fn target_factor(kind: EntityType, pose: Pose) -> f32 {
    if kind == EntityType::Frog && pose == Pose::LongJumping {
        0.0
    } else {
        WalkTargetFactor::of(kind).0
    }
}

pub(crate) fn target_speed(distance: f32, factor: f32) -> f32 {
    (factor * distance).min(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_speed_closes_four_tenths_of_the_gap_each_tick() {
        let mut walk = Walk::default();
        walk.advance(target_speed(0.1, 4.0), 1.0);
        assert!((walk.speed.current - 0.16).abs() < 1e-6);
        assert!((walk.position - 0.16).abs() < 1e-6);
        walk.advance(target_speed(0.1, 4.0), 1.0);
        assert!((walk.speed.current - 0.256).abs() < 1e-6);
        assert!((walk.position - 0.416).abs() < 1e-6);
        assert!((walk.speed.previous - 0.16).abs() < 1e-6);
    }

    #[test]
    fn the_target_saturates_at_one() {
        assert_eq!(target_speed(0.3, 4.0), 1.0);
        assert_eq!(target_speed(0.05, 25.0), 1.0);
    }

    #[test]
    fn a_frame_interpolates_and_caps_the_speed() {
        let walk = Walk {
            speed: Ticked {
                previous: 0.5,
                current: 1.5,
            },
            position: 3.0,
            scale: 3.0,
        };
        let frame = walk.frame(0.25);
        assert_eq!(frame.speed, 0.75);
        assert_eq!(frame.position, (3.0 - 1.5 * 0.75) * 3.0);
        assert_eq!(
            walk.frame(0.75).speed,
            1.0,
            "a hurt speed above 1 is capped"
        );
    }
}
