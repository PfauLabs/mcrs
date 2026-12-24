use bevy_app::AppExit;
use bevy_asset::{AssetServer, Assets};
use bevy_ecs::prelude::{Commands, MessageWriter, Res, ResMut};
use mcrs_minecraft_engine_dimensions::DimensionGenerators;
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_worldgen_generator::template_names::named_templates;
use mcrs_minecraft_worldgen_staging::WorldgenTemplates;
use tracing::error;

use crate::request_templates::wanted_structures;
use crate::template_asset::{TemplateAsset, template_handle};

pub(crate) fn write_templates(
    (asset_server, mut assets): (Res<AssetServer>, ResMut<Assets<TemplateAsset>>),
    (registries, generators): (Res<CurrentRegistries>, Res<DimensionGenerators>),
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    let names = match named_templates(&registries, wanted_structures(&generators)) {
        Ok(names) => names,
        Err(error) => {
            error!("the loaded registries cannot list their templates: {error}");
            exit.write(AppExit::error());
            return;
        }
    };
    let templates = names
        .into_iter()
        .filter_map(|id| {
            let handle = template_handle(&asset_server, &id)?;
            Some((id, assets.remove(&handle)?.template))
        })
        .collect();
    let unnamed: Vec<_> = assets.ids().collect();
    for id in unnamed {
        assets.remove(id);
    }
    commands.insert_resource(WorldgenTemplates(templates));
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_app::{App, TaskPoolPlugin, Update};
    use bevy_asset::io::memory::{Dir, MemoryAssetReader};
    use bevy_asset::io::{AssetSourceBuilder, AssetSourceId};
    use bevy_asset::{AssetApp, AssetPlugin};
    use mcrs_minecraft_registries::CurrentRegistries;
    use mcrs_minecraft_registry_fixtures::test_registries;
    use mcrs_minecraft_world_preset::dimension::StructureGeneration;
    use mcrs_minecraft_worldgen_fixtures::template;
    use std::path::Path;

    use crate::template_asset::{WorldgenAssetsPlugin, template_path};

    #[test]
    fn the_parsed_templates_move_out_of_the_assets_into_the_resource() {
        let registries = test_registries();
        let (id, bytes) = named_templates(registries, StructureGeneration::Off)
            .unwrap()
            .into_iter()
            .find_map(|id| template(&id).map(|bytes| (id, bytes)))
            .unwrap();
        let path = template_path(&id);
        let root = Dir::default();
        root.insert_asset(Path::new(&path), bytes);

        let mut app = App::new();
        app.register_asset_source(
            AssetSourceId::Default,
            AssetSourceBuilder::new(move || Box::new(MemoryAssetReader { root: root.clone() })),
        );
        app.add_plugins((
            TaskPoolPlugin::default(),
            AssetPlugin::default(),
            WorldgenAssetsPlugin,
        ))
        .insert_resource(CurrentRegistries::new(registries.clone()))
        .insert_resource(DimensionGenerators(Vec::new()));
        let handle = app
            .world()
            .resource::<AssetServer>()
            .load::<TemplateAsset>(path);
        while app
            .world()
            .resource::<Assets<TemplateAsset>>()
            .get(&handle)
            .is_none()
        {
            app.update();
        }
        app.add_systems(Update, write_templates);
        app.update();

        assert!(app.world().resource::<Assets<TemplateAsset>>().is_empty());
        assert!(
            app.world()
                .resource::<WorldgenTemplates>()
                .0
                .contains_key(&id)
        );
    }
}
