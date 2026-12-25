use glam::{DVec2, DVec3};
use mcrs_minecraft_entity_key::KeyedStream;
use mcrs_minecraft_trig::{Sine, radians_from_degrees};

const MIN_LENGTH_SQUARED: f64 = 1.0E-5;
const JITTER: f64 = 0.01;
const MAX_LIFT: f64 = 0.4;
const DEFAULT_STRENGTH: f64 = 0.4;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Knockback {
    pub strength: f32,
    pub yaw: f32,
    pub position: DVec3,
}

impl Knockback {
    #[must_use]
    pub fn push(
        &self,
        velocity: DVec3,
        target: Option<DVec3>,
        resistance: f64,
        footing: Footing,
        stream: &KeyedStream,
    ) -> DVec3 {
        let velocity = target.map_or(velocity, |target| {
            let away = self.position - target;
            knockback(
                velocity,
                DVec2::new(away.x, away.z),
                DEFAULT_STRENGTH,
                resistance,
                footing,
                stream,
            )
        });
        knockback(
            velocity,
            look(self.yaw),
            f64::from(self.strength),
            resistance,
            footing,
            stream,
        )
    }
}

fn look(yaw: f32) -> DVec2 {
    let radians = radians_from_degrees(yaw);
    DVec2::new(
        f64::from(Sine::Nearest.sin(radians)),
        -f64::from(Sine::Nearest.cos(radians)),
    )
}

#[must_use]
pub fn knockback(
    velocity: DVec3,
    direction: DVec2,
    strength: f64,
    resistance: f64,
    footing: Footing,
    stream: &KeyedStream,
) -> DVec3 {
    let power = strength * (1.0 - resistance);
    if power <= 0.0 {
        return velocity;
    }
    let mut direction = direction;
    let mut draw: u64 = 0;
    while direction.length_squared() < MIN_LENGTH_SQUARED {
        let x = (stream.unit(draw) - stream.unit(draw.wrapping_add(1))) * JITTER;
        let z = (stream.unit(draw.wrapping_add(2)) - stream.unit(draw.wrapping_add(3))) * JITTER;
        direction = DVec2::new(x, z);
        draw = draw.wrapping_add(4);
    }
    let push = direction / direction.length() * power;
    let y = match footing {
        Footing::Ground => f64::min(MAX_LIFT, velocity.y / 2.0 + power),
        Footing::Air => velocity.y,
    };
    DVec3::new(velocity.x / 2.0 - push.x, y, velocity.z / 2.0 - push.y)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Footing {
    Ground,
    Air,
}

impl Footing {
    #[must_use]
    pub const fn of(on_ground: bool) -> Self {
        if on_ground { Self::Ground } else { Self::Air }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mcrs_minecraft_entity_key::EntityUuid;

    const DEFAULT: f64 = 0.4;
    const SOUTH_TO_ATTACKER: DVec2 = DVec2::new(0.0, -2.0);
    const EAST_TO_ATTACKER: DVec2 = DVec2::new(-2.0, 0.0);
    const YAW_ZERO_EXTRA: DVec2 = DVec2::new(0.0, -1.0);

    #[derive(Clone, Copy)]
    struct Push {
        direction: DVec2,
        strength: f64,
    }

    struct Case<'a> {
        pushes: &'a [Push],
        resistance: f64,
        expected: DVec3,
    }

    #[test]
    fn attack_experiments() {
        let default = |direction| Push {
            direction,
            strength: DEFAULT,
        };
        let extra = Push {
            direction: YAW_ZERO_EXTRA,
            strength: 1.0,
        };
        let pig = [default(SOUTH_TO_ATTACKER)];
        let sheep = [default(EAST_TO_ATTACKER), extra];
        let goat = [default(SOUTH_TO_ATTACKER), extra];
        let cases = [
            Case {
                pushes: &pig,
                resistance: 0.0,
                expected: DVec3::new(0.0, 0.4, 0.4),
            },
            Case {
                pushes: &sheep,
                resistance: 0.0,
                expected: DVec3::new(0.2, 0.4, 1.0),
            },
            Case {
                pushes: &goat,
                resistance: 1.0,
                expected: DVec3::ZERO,
            },
        ];
        let stream = KeyedStream::new(&EntityUuid::from_u128(1), 0);
        for case in cases {
            let velocity = case.pushes.iter().fold(DVec3::ZERO, |velocity, push| {
                knockback(
                    velocity,
                    push.direction,
                    push.strength,
                    case.resistance,
                    Footing::Ground,
                    &stream,
                )
            });
            assert!(
                velocity.abs_diff_eq(case.expected, 1.0E-12),
                "{velocity} != {}",
                case.expected
            );
        }
    }

    #[test]
    fn the_extra_knockback_moves_the_target_along_the_look_direction() {
        let cases = [
            (0.0, DVec3::new(0.0, 0.4, 0.5)),
            (90.0, DVec3::new(-0.5, 0.4, 0.0)),
        ];
        let stream = KeyedStream::new(&EntityUuid::from_u128(1), 0);
        for (yaw, expected) in cases {
            let attack = Knockback {
                strength: 0.5,
                yaw,
                position: DVec3::ZERO,
            };
            let pushed = attack.push(DVec3::ZERO, None, 0.0, Footing::Ground, &stream);
            assert!(
                pushed.abs_diff_eq(expected, 1.0E-6),
                "yaw {yaw}: {pushed} != {expected}"
            );
        }
    }
}
