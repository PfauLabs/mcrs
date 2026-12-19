use bevy_ecs::entity::Entity;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::Res;
use bevy_ecs::system::ResMut;
use mcrs_minecraft_damage::HealthState;
use mcrs_minecraft_entity_key::EntityId;
use mcrs_minecraft_entity_key::EntityUuid;
use mcrs_minecraft_motion_state::BodyState;
use mcrs_minecraft_motion_state::OrientationState;
use mcrs_minecraft_protocol_field::Hand;
use mcrs_minecraft_protocol_field::SwingAnimationKind;

#[derive(Resource, Debug, Default)]
pub struct MobChanges {
    spawned: Vec<Spawned>,
    swings: Vec<Swung>,
}

impl MobChanges {
    #[must_use]
    pub fn spawned(&self) -> &[Spawned] {
        &self.spawned
    }

    #[must_use]
    pub fn swings(&self) -> &[Swung] {
        &self.swings
    }

    pub fn push_spawned(&mut self, spawned: Spawned) {
        self.spawned.push(spawned);
    }

    pub fn push_swing(
        &mut self,
        entity: Entity,
        hand: Hand,
        animation: SwingAnimationKind,
        duration: i32,
    ) {
        self.swings.push(Swung {
            entity,
            hand,
            animation,
            duration,
        });
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub struct Spawned {
    pub entity: Entity,
    pub id: EntityId,
    pub key: EntityUuid,
    pub body: BodyState,
    pub orientation: OrientationState,
    pub health: HealthState,
}

impl Spawned {
    #[must_use]
    pub const fn new(
        entity: Entity,
        id: EntityId,
        key: EntityUuid,
        body: BodyState,
        orientation: OrientationState,
        health: HealthState,
    ) -> Self {
        Self {
            entity,
            id,
            key,
            body,
            orientation,
            health,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Swung {
    pub entity: Entity,
    pub hand: Hand,
    pub animation: SwingAnimationKind,
    pub duration: i32,
}

pub(crate) fn has_mob_changes(changes: Res<MobChanges>) -> bool {
    !changes.spawned.is_empty() || !changes.swings.is_empty()
}

pub(crate) fn clear_mob_changes(mut changes: ResMut<MobChanges>) {
    changes.spawned.clear();
    changes.swings.clear();
}
