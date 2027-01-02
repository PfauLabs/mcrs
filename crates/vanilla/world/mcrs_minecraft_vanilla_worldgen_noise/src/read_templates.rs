use std::collections::BTreeSet;
use std::path::Path;

use bevy_asset::AssetServer;
use bevy_asset::io::{AssetReaderError, AssetSourceId};
use bevy_tasks::{ComputeTaskPool, TaskPool};
use mcrs_minecraft_assets::asset::read_whole;
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_worldgen_feature::template::{Template, decode_template};
use mcrs_minecraft_worldgen_generator::structures::Templates;
use tracing::{debug, error};

pub fn read_templates(
    asset_server: &AssetServer,
    names: &BTreeSet<ResourceLocationBuf>,
) -> Templates {
    let source = match asset_server.get_source(AssetSourceId::Default) {
        Ok(source) => source,
        Err(error) => {
            error!("no structure template can be read: {error}");
            return Templates::new();
        }
    };
    let reader = source.reader();
    let read = |id: &ResourceLocationBuf| {
        let path = format!("{}/structure/{}.nbt", id.namespace(), id.path());
        let id = id.clone();
        async move {
            match read_whole(reader, Path::new(&path)).await {
                Ok(bytes) => Some((id, decode(&path, &bytes)?)),
                Err(AssetReaderError::NotFound(_)) => None,
                Err(error) => {
                    error!(path, "the structure template cannot be read: {error}");
                    None
                }
            }
        }
    };
    let templates: Templates = ComputeTaskPool::get_or_init(TaskPool::default)
        .scope(|scope| names.iter().for_each(|id| scope.spawn(read(id))))
        .into_iter()
        .flatten()
        .collect();
    debug!(
        asked = names.len(),
        read = templates.len(),
        "read structure templates"
    );
    templates
}

fn decode(path: &str, bytes: &[u8]) -> Option<Template> {
    decode_template(bytes)
        .inspect_err(|error| error!(path, "the structure template does not decode: {error}"))
        .ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy_app::{App, TaskPoolPlugin};
    use bevy_asset::io::AssetSourceBuilder;
    use bevy_asset::io::memory::{Dir, MemoryAssetReader};
    use bevy_asset::{AssetApp, AssetPlugin};
    use mcrs_minecraft_assets::packs::{PackLayering, layered_reader};
    use mcrs_minecraft_worldgen_fixtures::template;

    #[test]
    fn a_template_is_read_from_the_highest_pack_layer_that_holds_it() {
        let id = |name: &str| ResourceLocationBuf::read(name).unwrap();
        let [igloo, skull] =
            ["minecraft:igloo/top", "minecraft:fossil/skull_1"].map(|name| template(&id(name)));
        let (igloo, skull) = (igloo.unwrap(), skull.unwrap());
        let root = Dir::default();
        for (path, bytes) in [
            ("minecraft/structure/base.nbt", &igloo),
            ("mcrs/datapacks/extra/pack.mcmeta", &Vec::new()),
            ("mcrs/datapacks/extra/example/structure/house.nbt", &igloo),
            ("example/structure/twice.nbt", &igloo),
            ("mcrs/datapacks/extra/example/structure/twice.nbt", &skull),
            ("example/structure/broken.nbt", &Vec::new()),
            ("example/structure/unnamed.nbt", &igloo),
        ] {
            root.insert_asset(Path::new(path), bytes.clone());
        }
        let layering = PackLayering {
            local_packs: vec!["extra".to_owned()],
            builtin: |_| None,
        };
        let mut app = App::new();
        app.register_asset_source(
            AssetSourceId::Default,
            AssetSourceBuilder::new(move || {
                let root = root.clone();
                layered_reader(Box::new(MemoryAssetReader { root }), &layering)
            }),
        );
        app.add_plugins((
            TaskPoolPlugin::default(),
            AssetPlugin {
                watch_for_changes_override: Some(false),
                ..AssetPlugin::default()
            },
        ));

        let names = [
            "minecraft:base",
            "example:house",
            "example:twice",
            "example:broken",
            "example:missing",
        ]
        .map(id)
        .into();
        let expected = [
            ("minecraft:base", &igloo),
            ("example:house", &igloo),
            ("example:twice", &skull),
        ]
        .map(|(name, bytes)| (id(name), decode_template(bytes).unwrap()))
        .into();
        assert_eq!(read_templates(app.world().resource(), &names), expected);
    }
}
