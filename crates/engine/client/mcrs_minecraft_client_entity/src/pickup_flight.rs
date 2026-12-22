use bevy_ecs::change_detection::DetectChangesMut;
use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::query::With;
use bevy_ecs::system::{Commands, Populated, Query};
use glam::DVec3;

const PICKUP_TICKS: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PickupCollector {
    LocalPlayer,
    Entity(Entity),
}

#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct PickupFlight {
    pub item_network_id: i32,
    pub start: DVec3,
    pub collector: PickupCollector,
    pub last_target: DVec3,
    pub start_age: u32,
    pub ticks: u8,
}

impl PickupFlight {
    #[must_use]
    pub fn progress(&self, partial_tick: f32) -> f32 {
        let t = ((f32::from(self.ticks) + partial_tick) / f32::from(PICKUP_TICKS)).clamp(0.0, 1.0);
        t * t
    }
}

pub(crate) fn step_pickup_flights(
    mut commands: Commands,
    mut flights: Populated<(Entity, &mut PickupFlight)>,
) {
    for (entity, flight) in &mut flights {
        let next = flight.ticks.saturating_add(1);
        flight
            .map_unchanged(|flight| &mut flight.ticks)
            .set_if_neq(next);
        if next >= PICKUP_TICKS {
            commands.entity(entity).despawn();
        }
    }
}

pub(crate) fn despawn_pickup_flights(
    flights: &Query<Entity, With<PickupFlight>>,
    mut commands: Commands,
) {
    for entity in flights {
        commands.entity(entity).try_despawn();
    }
}
