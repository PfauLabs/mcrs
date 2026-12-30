use bevy_ecs::resource::Resource;
use mcrs_minecraft_engine_dimension::WorldSave;
use mcrs_minecraft_registries::Registries;
use mcrs_minecraft_save::{
    LevelDat, SaveError, WorldGenSettings, restore_level_dat_backup, write_level_dat,
    write_world_gen_settings,
};
use mcrs_voxel::BlockPos;

#[derive(Clone, Debug, Default)]
pub struct WorldFiles {
    pub settings: Option<WorldGenSettings>,
    pub level: Option<LevelDat>,
}

impl WorldFiles {
    pub fn write(
        &self,
        WorldSave(dir): &WorldSave,
        registries: &Registries,
    ) -> Result<(), SaveError> {
        restore_level_dat_backup(dir)?;
        if let Some(settings) = &self.settings {
            write_world_gen_settings(dir, settings, registries)?;
        }
        if let Some(level) = &self.level {
            write_level_dat(dir, level)?;
        }
        Ok(())
    }
}

#[derive(Resource, Debug)]
pub enum FirstStart {
    Opening(WorldFiles),
    Choosing {
        level: Option<LevelDat>,
        spawn: Option<BlockPos>,
    },
}

impl Default for FirstStart {
    fn default() -> Self {
        Self::Opening(WorldFiles::default())
    }
}
