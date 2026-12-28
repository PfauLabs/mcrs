use bevy_app::{App, AppExit, Plugin, SubApp};
use bevy_asset::AssetPlugin;
use bevy_asset::io::{AssetSourceBuilders, AssetSourceId};
use mcrs_minecraft_assets::packs::{PackLayering, PackRoots, layered_file_source};
use mcrs_minecraft_engine_world::{DimensionBuild, DimensionBuilders, DimensionSeed, NotInSeed};

#[derive(Debug, Default)]
pub struct DimensionAssetsPlugin;

impl Plugin for DimensionAssetsPlugin {
    fn build(&self, app: &mut App) {
        let mut builders = app.world_mut().get_resource_or_init::<DimensionBuilders>();
        builders.seed::<PackRoots>();
        builders.seed::<PackLayering>();
        builders.add(add_asset_server);
    }

    fn finish(&self, app: &mut App) {
        let world = app.world();
        if !(world.contains_resource::<PackRoots>() && world.contains_resource::<PackLayering>()) {
            tracing::error!(
                "DimensionAssetsPlugin opens the packs of the server in each dimension, and the \
                 server selected no packs; add ServerCorePlugin, or leave out DimensionAssetsPlugin"
            );
            app.world_mut().write_message(AppExit::error());
        }
    }
}

fn add_asset_server(
    seed: &DimensionSeed,
    _: &DimensionBuild<'_>,
    sub_app: &mut SubApp,
) -> Result<(), NotInSeed> {
    let (Some(roots), Some(layering)) = (seed.get::<PackRoots>()?, seed.get::<PackLayering>()?)
    else {
        return Ok(());
    };
    sub_app
        .world_mut()
        .get_resource_or_init::<AssetSourceBuilders>()
        .insert(AssetSourceId::Default, layered_file_source(roots, layering));
    sub_app.add_plugins(AssetPlugin {
        watch_for_changes_override: Some(false),
        file_path: roots.assets.clone(),
        ..AssetPlugin::default()
    });
    Ok(())
}
