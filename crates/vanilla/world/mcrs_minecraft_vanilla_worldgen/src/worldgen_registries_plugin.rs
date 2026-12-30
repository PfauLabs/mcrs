use bevy_app::{App, AppExit, Plugin};
use mcrs_minecraft_registry_load::RegistryAdditions;
use mcrs_minecraft_worldgen_builtin::add_vanilla_worldgen;

pub struct WorldgenRegistriesPlugin;

impl Plugin for WorldgenRegistriesPlugin {
    fn build(&self, app: &mut App) {
        let added =
            add_vanilla_worldgen(&mut app.world_mut().get_resource_or_init::<RegistryAdditions>());
        if let Err(error) = added {
            tracing::error!("the built-in worldgen entries are unusable: {error}");
            app.world_mut().write_message(AppExit::error());
        }
    }
}
