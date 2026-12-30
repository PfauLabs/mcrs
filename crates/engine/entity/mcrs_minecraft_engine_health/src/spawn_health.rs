use bevy_ecs::lifecycle::Add;
use bevy_ecs::observer::On;
use bevy_ecs::system::{Commands, EntityCommands, Query};
use mcrs_minecraft_damage::{DyingState, HealthState, HitRecordState, HurtTimersState, max_health};
use mcrs_minecraft_engine_mob_attributes::Attributes;
use mcrs_minecraft_entity_attribute::AttributeInstances;
use mcrs_minecraft_entity_type_key::entity_type_keys::EntityType;

use crate::health::{Dying, DyingCause, Health, HitRecord, HurtTimers, stated_amount};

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
    let Some(health) = stated_amount(initial.health) else {
        return;
    };
    let parts = HealthParts::new(InitialHealth {
        health,
        absorption: stated_amount(initial.absorption).unwrap_or_default(),
        ..initial
    });
    match parts.dying {
        Some(dying) => entity.insert((parts.components, dying)),
        None => entity.insert(parts.components),
    };
}

pub(crate) fn give_start_health(
    add: On<Add<Attributes>>,
    attributes: Query<&Attributes>,
    mut commands: Commands,
) {
    let entity = add.event().entity;
    let Ok(attributes) = attributes.get(entity) else {
        return;
    };
    let health = HealthState::new(max_health(attributes.instances()));
    commands.entity(entity).insert_if_new(Health::new(health));
}
