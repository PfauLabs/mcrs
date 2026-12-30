use bevy_ecs::resource::Resource;
use bevy_math::DVec3;
use mcrs_minecraft_engine_entity::Rotation;
use mcrs_minecraft_save::RespawnData;

#[derive(Resource, Debug, Clone)]
pub struct SavedSpawn(pub RespawnData);

impl SavedSpawn {
    #[must_use]
    pub fn bottom_centre(&self) -> DVec3 {
        let [x, y, z] = self.0.pos;
        DVec3::new(f64::from(x) + 0.5, f64::from(y), f64::from(z) + 0.5)
    }

    #[must_use]
    pub fn rotation(&self) -> Rotation {
        Rotation::new(self.0.yaw, self.0.pitch)
    }
}

#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct SpawnOverride(pub DVec3);
