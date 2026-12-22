use crate::pickup_flight::{PickupFlight, despawn_pickup_flights};
use crate::remembered_vehicle::RememberedVehicle;
use rustc_hash::FxHashMap;

use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_ecs::resource::Resource;
use bevy_ecs::system::{Commands, Query, ResMut};

#[derive(Resource, Clone, Debug, Default, PartialEq)]
pub struct NetworkEntities(FxHashMap<i32, Entity>);

impl NetworkEntities {
    #[must_use]
    pub fn get(&self, network_id: i32) -> Option<Entity> {
        self.0.get(&network_id).copied()
    }

    pub(crate) fn insert(&mut self, network_id: i32, entity: Entity) -> Option<Entity> {
        self.0.insert(network_id, entity)
    }

    pub(crate) fn remove(&mut self, network_id: i32) -> Option<Entity> {
        self.0.remove(&network_id)
    }

    pub(crate) fn despawn_all(&mut self, mut commands: Commands) {
        for (_, entity) in self.0.drain() {
            commands.entity(entity).try_despawn();
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

pub(crate) fn clear_network_entities(
    mut entities: ResMut<NetworkEntities>,
    mut remembered: ResMut<RememberedVehicle>,
    flights: Query<Entity, With<PickupFlight>>,
    mut commands: Commands,
) {
    remembered.forget();
    entities.despawn_all(commands.reborrow());
    despawn_pickup_flights(&flights, commands);
}
