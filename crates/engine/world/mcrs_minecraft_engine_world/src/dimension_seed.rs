use std::any::type_name;

use bevy_ecs::resource::Resource;
use bevy_ecs::world::World;

use crate::stage_hosts::{StageHosts, StagePools};
use crate::world_placement::WorldPlacement;

pub struct DimensionSeed(World);

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("a builder reads {resource}, which no plugin adds to the seed of a dimension")]
pub struct NotInSeed {
    pub resource: &'static str,
}

impl DimensionSeed {
    pub(crate) fn new(host: &World) -> Self {
        let mut seed = Self(World::new());
        seed.take::<WorldPlacement>(host);
        seed.take::<StagePools>(host);
        seed
    }

    pub(crate) fn take<R: Resource + Clone>(&mut self, host: &World) {
        self.0.register_component::<R>();
        if let Some(value) = host.get_resource::<R>() {
            self.0.insert_resource(value.clone());
        }
    }

    pub fn get<R: Resource>(&self) -> Result<Option<&R>, NotInSeed> {
        if self.0.component_id::<R>().is_none() {
            return Err(NotInSeed {
                resource: type_name::<R>(),
            });
        }
        Ok(self.0.get_resource::<R>())
    }

    #[must_use]
    pub fn stage_hosts(&self) -> StageHosts<'_> {
        StageHosts::of(&self.0)
    }
}
