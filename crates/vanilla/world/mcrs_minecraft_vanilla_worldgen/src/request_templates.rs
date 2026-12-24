use bevy_asset::{
    AssetServer,
    io::{AssetReaderError, AssetSourceId, ErasedAssetReader},
};
use bevy_ecs::prelude::{Res, ResMut};
use bevy_tasks::futures_lite::StreamExt;
use mcrs_minecraft_assets::LoadedRegistryAssets;
use mcrs_minecraft_engine_dimensions::DimensionGenerators;
use mcrs_minecraft_registries::{CurrentRegistries, Registries};
use mcrs_minecraft_resource::ResourceLocationBuf;
use mcrs_minecraft_vanilla_worldgen_noise::structure_sources;
use mcrs_minecraft_world_preset::dimension::StructureGeneration;
use mcrs_minecraft_worldgen_generator::template_names::named_templates;
use std::{collections::BTreeSet, path::Path};

use crate::template_asset::{TemplateAsset, template_path};

const TEMPLATE_FOLDER: &str = "minecraft/structure";

fn list_registry_files(asset_server: &AssetServer, folder: &str, extension: &str) -> Vec<String> {
    let mut files: BTreeSet<String> = match asset_server.get_source(AssetSourceId::Default) {
        Ok(source) => {
            let reader = source.reader();
            bevy_tasks::block_on(walk_files(reader, std::path::PathBuf::from(folder)))
                .into_iter()
                .filter(|p| p.extension().and_then(|s| s.to_str()) == Some(extension))
                .filter_map(|p| p.to_str().map(str::to_owned))
                .collect()
        }
        Err(err) => {
            tracing::warn!(folder, %err, "default AssetSource missing");
            BTreeSet::new()
        }
    };
    files.extend(mcrs_minecraft_worldgen_builtin::template_paths(folder));
    files.into_iter().collect()
}

pub(crate) fn wanted_structures(generators: &DimensionGenerators) -> StructureGeneration {
    match structure_sources(generators).next() {
        Some(_) => StructureGeneration::On,
        None => StructureGeneration::Off,
    }
}

fn request_templates(
    asset_server: &AssetServer,
    registries: &Registries,
    loaded: &mut LoadedRegistryAssets,
    structures: StructureGeneration,
) {
    let listed = match structures {
        StructureGeneration::On => list_registry_files(asset_server, TEMPLATE_FOLDER, "nbt"),
        StructureGeneration::Off => Vec::new(),
    };
    let named = named_templates(registries, structures).unwrap_or_else(|error| {
        tracing::error!("the loaded registries cannot list their templates: {error}");
        BTreeSet::new()
    });
    let files = match asset_server.get_source(AssetSourceId::Default) {
        Ok(source) => bevy_tasks::block_on(with_named_templates(source.reader(), listed, &named)),
        Err(_) => listed,
    };
    let count = files.len();
    for path in files {
        loaded.push(asset_server.load::<TemplateAsset>(path).untyped());
    }
    tracing::info!(count, ?structures, "requested structure templates");
}

async fn with_named_templates(
    reader: &dyn ErasedAssetReader,
    listed: Vec<String>,
    named: &BTreeSet<ResourceLocationBuf>,
) -> Vec<String> {
    let mut files: BTreeSet<String> = listed.into_iter().collect();
    for id in named {
        let path = template_path(id);
        if !files.contains(&path)
            && !matches!(
                reader.read(Path::new(&path)).await,
                Err(AssetReaderError::NotFound(_))
            )
        {
            files.insert(path);
        }
    }
    files.into_iter().collect()
}

pub(crate) fn request_data_pack_templates(
    asset_server: Res<AssetServer>,
    registries: Res<CurrentRegistries>,
    mut loaded: ResMut<LoadedRegistryAssets>,
    generators: Option<Res<DimensionGenerators>>,
) {
    let Some(generators) = generators else {
        return;
    };
    request_templates(
        &asset_server,
        &registries,
        &mut loaded,
        wanted_structures(&generators),
    );
}

async fn walk_files(
    reader: &dyn bevy_asset::io::ErasedAssetReader,
    root: std::path::PathBuf,
) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    let mut stack = vec![root];
    while let Some(directory) = stack.pop() {
        let Ok(mut entries) = reader.read_directory(&directory).await else {
            continue;
        };
        while let Some(path) = entries.next().await {
            if mcrs_minecraft_assets::packs::is_directory(reader, &path).await {
                stack.push(path);
            } else {
                files.push(path);
            }
        }
    }
    files
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::template_asset::{WorldgenAssetsPlugin, template_handle};
    use bevy_app::{App, TaskPoolPlugin};
    use bevy_asset::io::AssetSourceBuilder;
    use bevy_asset::io::memory::{Dir, MemoryAssetReader};
    use bevy_asset::{AssetApp, AssetPlugin};
    use mcrs_minecraft_assets::packs::{PackLayering, layered_reader};
    use mcrs_minecraft_datapack::{DirectoryEntry, DirectoryPacks, PackSource, ReadError};
    use mcrs_minecraft_registry_load::RegistryAdditions;
    use mcrs_minecraft_worldgen_builtin::add_vanilla_worldgen;

    #[test]
    fn a_named_template_is_requested_when_any_pack_layer_holds_it() {
        let root = Dir::default();
        for path in [
            "minecraft/structure/listed.nbt",
            "minecraft/structure/unlisted.nbt",
            "mcrs/datapacks/extra/pack.mcmeta",
            "mcrs/datapacks/extra/example/structure/house.nbt",
            "example/structure/twice.nbt",
            "mcrs/datapacks/extra/example/structure/twice.nbt",
            "example/structure/unnamed.nbt",
        ] {
            root.insert_asset(Path::new(path), Vec::new());
        }
        let layering = PackLayering {
            local_packs: vec!["extra".to_owned()],
            builtin: |_| None,
        };
        let reader = layered_reader(Box::new(MemoryAssetReader { root }), &layering);
        let named = [
            "minecraft:listed",
            "minecraft:unlisted",
            "example:house",
            "example:twice",
            "minecraft:missing",
        ]
        .map(|id| ResourceLocationBuf::read(id).unwrap())
        .into();

        let files = bevy_tasks::block_on(with_named_templates(
            &*reader,
            vec!["minecraft/structure/listed.nbt".to_owned()],
            &named,
        ));
        assert_eq!(
            files,
            [
                "example/structure/house.nbt",
                "example/structure/twice.nbt",
                "minecraft/structure/listed.nbt",
                "minecraft/structure/unlisted.nbt",
            ]
        );
    }

    struct WithExtraPack {
        base: DirectoryPacks,
        files: Vec<(String, Vec<u8>)>,
    }

    impl PackSource for WithExtraPack {
        fn read(&self, path: &str) -> Result<Vec<u8>, ReadError> {
            match self.files.iter().find(|(file, _)| file == path) {
                Some((_, bytes)) => Ok(bytes.clone()),
                None => self.base.read(path),
            }
        }

        fn list(&self, directory: &str) -> Result<Vec<DirectoryEntry>, ReadError> {
            let mut listed = self.base.list(directory)?;
            let prefix = format!("{directory}/");
            for (path, _) in &self.files {
                let Some(rest) = path.strip_prefix(&prefix) else {
                    continue;
                };
                let (name, directory) = match rest.split_once('/') {
                    Some((name, _)) => (name, true),
                    None => (rest, false),
                };
                if !listed.iter().any(|entry| entry.name == name) {
                    listed.push(DirectoryEntry {
                        name: name.to_owned(),
                        directory,
                    });
                }
            }
            Ok(listed)
        }
    }

    fn asset_app(root: Dir, layering: PackLayering) -> App {
        let mut app = App::new();
        app.register_asset_source(
            AssetSourceId::Default,
            AssetSourceBuilder::new(move || {
                layered_reader(
                    Box::new(MemoryAssetReader { root: root.clone() }),
                    &layering,
                )
            }),
        );
        app.add_plugins((
            TaskPoolPlugin::default(),
            AssetPlugin::default(),
            WorldgenAssetsPlugin,
        ));
        app
    }

    #[test]
    fn a_world_without_structures_requests_only_the_templates_of_its_features() {
        use mcrs_minecraft_registry_fixtures::test_registries;

        let templates = [
            ("minecraft:fossil/skull_1", true),
            ("minecraft:igloo/top", false),
            (
                "minecraft:village/plains/town_centers/plains_fountain_01",
                false,
            ),
            ("example:unnamed", false),
        ]
        .map(|(id, wanted)| (ResourceLocationBuf::read(id).unwrap(), wanted));
        let root = Dir::default();
        for (id, _) in &templates {
            root.insert_asset(Path::new(&template_path(id)), Vec::new());
        }
        let app = asset_app(
            root,
            PackLayering {
                local_packs: Vec::new(),
                builtin: |_| None,
            },
        );
        let server = app.world().resource::<AssetServer>();

        let mut loaded = LoadedRegistryAssets::default();
        request_templates(
            server,
            test_registries(),
            &mut loaded,
            StructureGeneration::Off,
        );

        let requested = templates
            .clone()
            .map(|(id, _)| (id.clone(), template_handle(server, &id).is_some()));
        assert_eq!(requested, templates);
    }

    #[test]
    fn a_template_named_only_by_an_extra_pack_pool_is_requested() {
        use mcrs_minecraft_registry_fixtures::load_registries;

        let element = |template: &str| {
            format!(
                r#"{{"weight":1,"element":{{"element_type":"minecraft:single_pool_element","location":"{template}","processors":"minecraft:empty","projection":"rigid"}}}}"#
            )
        };
        let pool = format!(
            r#"{{"fallback":"minecraft:empty","elements":[{},{}]}}"#,
            element("example:house"),
            element("example:missing")
        );

        let assets = std::fs::canonicalize("../../../..").unwrap().join("assets");
        let metadata = std::fs::read(assets.join("mcrs/datapacks/beta/pack.mcmeta")).unwrap();
        let source = WithExtraPack {
            base: DirectoryPacks::new(
                assets,
                mcrs_minecraft_client_jar::vanilla_dir()
                    .expect("the vanilla data pack is installed")
                    .to_owned(),
            ),
            files: vec![
                ("mcrs/datapacks/extra/pack.mcmeta".to_owned(), metadata),
                (
                    "mcrs/datapacks/extra/example/worldgen/template_pool/camp.json".to_owned(),
                    pool.into_bytes(),
                ),
            ],
        };
        let mut additions = RegistryAdditions::default();
        add_vanilla_worldgen(&mut additions).unwrap();
        additions.local_packs.push("extra".to_owned());
        let (registries, _) =
            load_registries(&source, additions).unwrap_or_else(|error| panic!("{error}"));

        let root = Dir::default();
        root.insert_asset(Path::new("minecraft/structure/listed.nbt"), Vec::new());
        root.insert_asset(Path::new("mcrs/datapacks/extra/pack.mcmeta"), Vec::new());
        root.insert_asset(
            Path::new("mcrs/datapacks/extra/example/structure/house.nbt"),
            Vec::new(),
        );
        let layering = PackLayering {
            local_packs: vec!["extra".to_owned()],
            builtin: |_| None,
        };
        let app = asset_app(root, layering);
        let server = app.world().resource::<AssetServer>();

        let mut loaded = LoadedRegistryAssets::default();
        request_templates(server, &registries, &mut loaded, StructureGeneration::On);

        let requested = |id: &str| template_handle(server, &ResourceLocationBuf::read(id).unwrap());
        assert!(requested("example:house").is_some());
        assert!(requested("example:missing").is_none());
    }
}
