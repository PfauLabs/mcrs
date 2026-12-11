use bevy_app::AppExit;
use bevy_asset::{AssetServer, Assets};
use bevy_ecs::prelude::{Commands, MessageWriter, Res};
use mcrs_minecraft_registries::CurrentRegistries;
use mcrs_minecraft_worldgen_generator::template_names::named_templates;
use mcrs_minecraft_worldgen_staging::WorldgenTemplates;
use tracing::error;

use crate::template_asset::TemplateAsset;
use crate::template_handle::template_handle;

pub(crate) fn write_templates(
    (asset_server, assets): (Res<AssetServer>, Res<Assets<TemplateAsset>>),
    registries: Res<CurrentRegistries>,
    mut commands: Commands,
    mut exit: MessageWriter<AppExit>,
) {
    let names = match named_templates(&registries) {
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
            Some((id, assets.get(&handle)?.template.clone()))
        })
        .collect();
    commands.insert_resource(WorldgenTemplates(templates));
}
