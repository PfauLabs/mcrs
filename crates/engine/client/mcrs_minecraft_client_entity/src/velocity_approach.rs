use bevy_ecs::prelude::*;
use glam::DVec3;
use mcrs_minecraft_engine_entity::Velocity;
use mcrs_minecraft_engine_entity_motion::Contacts;
use mcrs_minecraft_engine_entity_motion_state::ticked;
use mcrs_minecraft_entity_visual::{Living, Motion};
use mcrs_minecraft_motion_state::Age;

const DECAY: f64 = 0.98;
const CUTOFF: f64 = 0.003;
const APPROACH_TICKS: u8 = 3;

#[derive(Component, Clone, Copy, Debug, Default, PartialEq)]
pub struct VelocityApproach(Option<Approach>);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Approach {
    target: DVec3,
    remaining_ticks: u8,
}

impl VelocityApproach {
    #[must_use]
    pub(crate) const fn toward(target: DVec3) -> Self {
        Self(Some(Approach {
            target,
            remaining_ticks: APPROACH_TICKS,
        }))
    }
}

impl Approach {
    fn step(self, value: DVec3) -> (DVec3, Option<Self>) {
        let value = value + (self.target - value) / f64::from(self.remaining_ticks);
        let remaining_ticks = self.remaining_ticks.saturating_sub(1);
        let next = (remaining_ticks > 0).then_some(Self {
            remaining_ticks,
            ..self
        });
        (value, next)
    }
}

fn decayed(velocity: DVec3) -> DVec3 {
    let cut = |axis: f64| if axis.abs() < CUTOFF { 0.0 } else { axis };
    let value = velocity * DECAY;
    DVec3::new(cut(value.x), cut(value.y), cut(value.z))
}

pub(crate) fn tick_velocities(
    mut entities: Populated<
        (
            Ref<Age>,
            &Motion,
            &mut Velocity,
            Option<&mut VelocityApproach>,
        ),
        (With<Living>, Without<Contacts>),
    >,
) {
    for (age, motion, mut velocity, approach) in &mut entities {
        if !ticked(&age) {
            continue;
        }
        if let Some(mut approach) = approach {
            if let Some(pending) = approach.0 {
                let (value, next) = pending.step(velocity.0);
                velocity.set_if_neq(Velocity(value));
                approach.set_if_neq(VelocityApproach(next));
            }
        } else if !motion.interpolation.is_active() {
            velocity.set_if_neq(Velocity(decayed(velocity.0)));
        }
    }
}
