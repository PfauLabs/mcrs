use bevy_ecs::system::EntityCommands;
use bevy_ecs::world::EntityWorldMut;
use mcrs_minecraft_damage::{DyingState, HealthState, HitRecordState, HurtTimersState, max_health};
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::health::{Dying, DyingCause, Health, HitRecord, HurtTimers};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InitialHealth {
    pub health: f32,
    pub absorption: f32,
    pub hurt_time: u8,
    pub death_time: u8,
    pub dying: DyingCause,
}

impl InitialHealth {
    #[must_use]
    pub const fn new(health: f32) -> Self {
        Self {
            health,
            absorption: 0.0,
            hurt_time: 0,
            death_time: 0,
            dying: DyingCause::NoHealth,
        }
    }

    #[must_use]
    pub fn full_player(attributes: Option<&Attributes>) -> Self {
        Self::new(player_max_health(attributes))
    }

    #[must_use]
    pub fn saved_player(attributes: Option<&Attributes>, saved: f32) -> Self {
        let max = player_max_health(attributes);
        if saved.is_finite() {
            Self::new(saved.max(0.0).min(max))
        } else {
            Self::new(max)
        }
    }
}

#[must_use]
pub fn player_max_health(attributes: Option<&Attributes>) -> f32 {
    match attributes {
        Some(attributes) => max_health(attributes.instances()),
        None => type_max_health(EntityType::Player),
    }
}

#[must_use]
pub fn type_max_health(entity_type: EntityType) -> f32 {
    mcrs_minecraft_entity::attribute_bases(entity_type)
        .map_or(0.0, |bases| max_health(&AttributeInstances::new(bases)))
}

struct HealthParts {
    components: (Health, HurtTimers, HitRecord),
    dying: Option<Dying>,
}

impl HealthParts {
    fn new(initial: InitialHealth) -> Self {
        let health = HealthState {
            health: initial.health,
            absorption: initial.absorption,
        };
        let timers = HurtTimersState {
            hurt_time: initial.hurt_time,
            ..HurtTimersState::default()
        };
        let dying = (!health.has_health()).then(|| {
            Dying::new(
                DyingState {
                    death_time: initial.death_time,
                },
                initial.dying,
            )
        });
        Self {
            components: (
                Health::new(health),
                HurtTimers::new(timers),
                HitRecord::new(HitRecordState::default()),
            ),
            dying,
        }
    }
}

pub fn spawn_health(mut entity: EntityCommands, initial: InitialHealth) {
    let parts = HealthParts::new(initial);
    entity.insert(parts.components);
    match parts.dying {
        Some(dying) => entity.insert(dying),
        None => entity.remove::<Dying>(),
    };
}

pub fn spawn_health_now(entity: &mut EntityWorldMut, initial: InitialHealth) {
    let parts = HealthParts::new(initial);
    entity.insert(parts.components);
    match parts.dying {
        Some(dying) => entity.insert(dying),
        None => entity.remove::<Dying>(),
    };
}
