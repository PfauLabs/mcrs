use bevy_ecs::component::Component;
use bevy_ecs::entity::Entity;
use bevy_ecs::system::{Commands, Query, Res, SystemParam};
use bevy_ecs::world::World;
use bevy_math::DVec3;
use mcrs_minecraft_dimension_key::registry_keys::Dimension;
use mcrs_minecraft_engine_channel::RoutedDeparture;
use mcrs_minecraft_engine_dimension::{DimensionList, RunningDimension, RunningDimensions};
use mcrs_minecraft_engine_dimensions::DimensionError;
use mcrs_minecraft_engine_entity::{Rotation, Transform};
use mcrs_minecraft_engine_player_flow::Departure;
use mcrs_minecraft_engine_player_state::Arrival;
use mcrs_minecraft_engine_session::SessionPlacement;
use mcrs_minecraft_engine_shared::SavedSpawn;
use mcrs_minecraft_resource::ResourceKeyBuf;

#[derive(Component, Clone, Copy, Debug, PartialEq, Eq)]
#[component(storage = "SparseSet")]
pub enum ClosedDoor {
    Evicted,
    Closing,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct WorldSpawn {
    pub(crate) label: Entity,
    pub(crate) dimension: ResourceKeyBuf<Dimension>,
    pub(crate) transform: Transform,
}

#[derive(SystemParam)]
pub struct WorldSpawnDimension<'w> {
    running: Res<'w, RunningDimensions>,
    saved: Option<Res<'w, SavedSpawn>>,
    listed: Option<Res<'w, DimensionList>>,
}

impl WorldSpawnDimension<'_> {
    #[must_use]
    pub fn label(&self) -> Option<Entity> {
        spawn_dimension(&self.running, self.saved.as_deref(), self.listed.as_deref())
            .map(|dimension| dimension.label)
    }
}

fn spawn_dimension<'r>(
    running: &'r RunningDimensions,
    saved: Option<&SavedSpawn>,
    listed: Option<&DimensionList>,
) -> Option<&'r RunningDimension> {
    running
        .world_spawn(saved.map(|saved| &saved.0.dimension))
        .or_else(|| running.find(listed?.keys().first()?))
}

pub(crate) fn world_spawn(host: &World) -> Option<WorldSpawn> {
    let saved = host.get_resource::<SavedSpawn>();
    let dimension = spawn_dimension(
        host.get_resource::<RunningDimensions>()?,
        saved,
        host.get_resource::<DimensionList>(),
    )?;
    let transform = saved.map_or_else(Transform::default, |SavedSpawn(spawn)| {
        let [x, y, z] = spawn.pos;
        Transform {
            translation: DVec3::new(f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5),
            rotation: Rotation::new(spawn.yaw, spawn.pitch),
        }
    });
    Some(WorldSpawn {
        label: dimension.label,
        dimension: dimension.key.clone(),
        transform,
    })
}

pub(crate) fn evicted_to(host: &World, label: Entity) -> Option<WorldSpawn> {
    host.get::<ClosedDoor>(label)
        .and_then(|_| world_spawn(host))
}

pub(crate) fn route(host: &World, source: Entity, mut departure: Departure) -> RoutedDeparture {
    let destination = host
        .get_resource::<RunningDimensions>()
        .and_then(|running| running.find(&departure.to))
        .map(|found| found.label)
        .filter(|&label| label != source);
    let door_is_closed = destination.is_some_and(|label| host.get::<ClosedDoor>(label).is_some());
    if door_is_closed && let Some(spawn) = world_spawn(host) {
        departure.to = spawn.dimension;
        departure.arrival = Arrival {
            kept: departure.arrival.kept,
            ..Arrival::at_world_spawn(spawn.transform)
        };
        return RoutedDeparture {
            destination: Some(spawn.label),
            departure,
        };
    }
    RoutedDeparture {
        destination,
        departure,
    }
}

#[derive(SystemParam)]
pub(crate) struct DimensionDoors<'w, 's> {
    spawn: WorldSpawnDimension<'w>,
    placements: Query<'w, 's, &'static SessionPlacement>,
    doors: Query<'w, 's, &'static ClosedDoor>,
}

impl DimensionDoors<'_, '_> {
    pub(crate) fn state(&self, label: Entity) -> Option<ClosedDoor> {
        self.doors.get(label).ok().copied()
    }

    pub(crate) fn close(&self, label: Entity, mut commands: Commands) {
        if self.state(label).is_none() {
            commands.entity(label).try_insert(ClosedDoor::Closing);
        }
    }

    pub(crate) fn is_empty(&self, label: Entity) -> bool {
        self.placements
            .iter()
            .all(|placement| placement.place().dim() != Some(label))
    }

    pub(crate) fn check_evict(&self, label: Entity) -> Result<(), DimensionError> {
        if self.spawn.label() == Some(label) {
            return Err(DimensionError::HoldsWorldSpawn);
        }
        Ok(())
    }

    pub(crate) fn check_close(&self, label: Entity) -> Result<(), DimensionError> {
        self.check_evict(label)?;
        if self.is_empty(label) {
            Ok(())
        } else {
            Err(DimensionError::PlayersInside)
        }
    }
}
